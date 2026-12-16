use std::sync::Arc;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use url::Url;

use crate::reader_css::READER_CSS_MARKER;

const ABSOLUTE_UNITS: [&str; 7] = ["px", "pt", "pc", "in", "cm", "mm", "q"];

/// Wrap a book's resource provider so that stylesheets are scaled in memory.
/// Relative font sizes already scale through the reader's root font size; this
/// pass only widens absolute-fixed sizes in book CSS.
pub fn resources(inner: Arc<dyn NetProvider>, factor: f32) -> Arc<dyn NetProvider> {
    if is_identity(factor) {
        inner
    } else {
        Arc::new(ScaledResources { inner, factor })
    }
}

struct ScaledResources {
    inner: Arc<dyn NetProvider>,
    factor: f32,
}

impl NetProvider for ScaledResources {
    fn fetch(&self, doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        if is_css_request(&request.url) {
            let factor = self.factor;
            self.inner.fetch(
                doc_id,
                request,
                Box::new(ScaledCssHandler {
                    inner: handler,
                    factor,
                }),
            );
        } else {
            self.inner.fetch(doc_id, request, handler);
        }
    }

    fn is_noop(&self) -> bool {
        self.inner.is_noop()
    }
}

struct ScaledCssHandler {
    inner: Box<dyn NetHandler>,
    factor: f32,
}

impl NetHandler for ScaledCssHandler {
    fn bytes(self: Box<Self>, resolved_url: String, bytes: Bytes) {
        let scaled = match std::str::from_utf8(&bytes) {
            Ok(css) => Bytes::from(scale_css(css, self.factor).into_bytes()),
            Err(_) => bytes,
        };
        self.inner.bytes(resolved_url, scaled);
    }

    fn error(self: Box<Self>, url: String, error: String) {
        self.inner.error(url, error);
    }
}

fn is_css_request(url: &Url) -> bool {
    if url.scheme() == "data" {
        return url
            .as_str()
            .to_ascii_lowercase()
            .starts_with("data:text/css");
    }
    url.path().to_ascii_lowercase().ends_with(".css")
}

fn is_identity(factor: f32) -> bool {
    !factor.is_finite() || factor <= 0.0 || (factor - 1.0).abs() < 0.0001
}

/// Scale absolute font sizes in book HTML: `<style>` blocks and inline
/// `style` attributes. The reader's own injected stylesheet is marked and is
/// left exactly as the reader wrote it.
pub fn scale_html(html: &str, factor: f32) -> String {
    if is_identity(factor) {
        return html.to_string();
    }
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len() + 64);
    let mut index = 0;
    while index < bytes.len() {
        let Some(offset) = html[index..].find('<') else {
            out.push_str(&html[index..]);
            break;
        };
        let lt = index + offset;
        out.push_str(&html[index..lt]);

        if html[lt..].starts_with("<!--") {
            if let Some(end) = html[lt + 4..].find("-->") {
                let end = lt + 4 + end + 3;
                out.push_str(&html[lt..end]);
                index = end;
            } else {
                out.push_str(&html[lt..]);
                break;
            }
            continue;
        }
        if html[lt..].starts_with("<![CDATA[") {
            if let Some(end) = html[lt + 9..].find("]]>") {
                let end = lt + 9 + end + 3;
                out.push_str(&html[lt..end]);
                index = end;
            } else {
                out.push_str(&html[lt..]);
                break;
            }
            continue;
        }
        if html[lt..].starts_with("<!") || html[lt..].starts_with("<?") || html[lt..].starts_with("</")
        {
            if let Some(gt) = find_tag_end(html, lt + 1) {
                out.push_str(&html[lt..=gt]);
                index = gt + 1;
            } else {
                out.push_str(&html[lt..]);
                break;
            }
            continue;
        }

        let Some(gt) = find_tag_end(html, lt + 1) else {
            out.push_str(&html[lt..]);
            break;
        };
        let inner = &html[lt + 1..gt];
        let (tag_name, self_closing) = tag_name_and_self_closing(inner);
        out.push('<');
        out.push_str(&scale_tag_attributes(inner, factor));
        out.push('>');
        index = gt + 1;

        let lower = tag_name.to_ascii_lowercase();
        if lower == "style" && !self_closing {
            if let Some((close_start, close_end)) = find_closing_tag(html, index, "style") {
                let css = &html[index..close_start];
                if css.contains(READER_CSS_MARKER) {
                    out.push_str(css);
                } else {
                    out.push_str(&scale_css(css, factor));
                }
                out.push_str(&html[close_start..close_end]);
                index = close_end;
            } else {
                let css = &html[index..];
                if css.contains(READER_CSS_MARKER) {
                    out.push_str(css);
                } else {
                    out.push_str(&scale_css(css, factor));
                }
                index = bytes.len();
            }
        } else if is_raw_text_element(&lower) {
            if let Some((_close_start, close_end)) = find_closing_tag(html, index, &lower) {
                out.push_str(&html[index..close_end]);
                index = close_end;
            } else {
                out.push_str(&html[index..]);
                index = bytes.len();
            }
        }
    }
    out
}

fn is_raw_text_element(name: &str) -> bool {
    matches!(
        name,
        "script" | "textarea" | "title" | "xmp" | "iframe" | "noembed" | "noframes" | "plaintext"
    )
}

fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut quote = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(open) = quote {
            if byte == open {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn tag_name_and_self_closing(inner: &str) -> (String, bool) {
    let name_end = inner
        .find(|character: char| character.is_ascii_whitespace() || character == '/')
        .unwrap_or(inner.len());
    (
        inner[..name_end].to_string(),
        inner.trim_end().ends_with('/'),
    )
}

fn find_closing_tag(html: &str, from: usize, tag: &str) -> Option<(usize, usize)> {
    let needle = format!("</{tag}");
    let mut search = from;
    while let Some(offset) = find_ascii_case_insensitive(&html[search..], &needle) {
        let start = search + offset;
        let after_name = start + 2 + tag.len();
        if let Some(next) = html.as_bytes().get(after_name).copied() {
            if !next.is_ascii_whitespace() && next != b'>' {
                search = start + 1;
                continue;
            }
        }
        let end = find_tag_end(html, after_name)?;
        return Some((start, end + 1));
    }
    None
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return Some(0);
    }
    let haystack = haystack.as_bytes();
    if needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(left, right)| left.eq_ignore_ascii_case(right))
    })
}

fn scale_tag_attributes(tag_inner: &str, factor: f32) -> String {
    let bytes = tag_inner.as_bytes();
    let name_end = tag_inner
        .find(|character: char| character.is_ascii_whitespace() || character == '/')
        .unwrap_or(tag_inner.len());
    let mut out = String::with_capacity(tag_inner.len() + 32);
    out.push_str(&tag_inner[..name_end]);
    let mut index = name_end;
    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            out.push_str(&tag_inner[start..index]);
            continue;
        }
        if bytes[index] == b'/' {
            out.push('/');
            index += 1;
            continue;
        }

        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = &tag_inner[name_start..index];
        out.push_str(name);
        let whitespace_start = index;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        out.push_str(&tag_inner[whitespace_start..index]);
        if index >= bytes.len() || bytes[index] != b'=' {
            continue;
        }
        out.push('=');
        index += 1;
        let whitespace_start = index;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        out.push_str(&tag_inner[whitespace_start..index]);
        if index >= bytes.len() {
            break;
        }
        if bytes[index] == b'"' || bytes[index] == b'\'' {
            let quote = bytes[index];
            out.push(quote as char);
            index += 1;
            let value_start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            let value = &tag_inner[value_start..index];
            if name.eq_ignore_ascii_case("style") {
                out.push_str(&scale_css(value, factor));
            } else {
                out.push_str(value);
            }
            if index < bytes.len() {
                out.push(quote as char);
                index += 1;
            }
        } else {
            let value_start = index;
            while index < bytes.len()
                && !bytes[index].is_ascii_whitespace()
                && bytes[index] != b'>'
            {
                index += 1;
            }
            let value = &tag_inner[value_start..index];
            if name.eq_ignore_ascii_case("style") {
                out.push_str(&scale_css(value, factor));
            } else {
                out.push_str(value);
            }
        }
    }
    out
}

/// Scale absolute font sizes in a stylesheet, leaving every other value and
/// relative unit untouched.
pub fn scale_css(css: &str, factor: f32) -> String {
    if is_identity(factor) {
        return css.to_string();
    }
    let mut replacements = Vec::new();
    for boundary in css_boundaries(css) {
        parse_font_declaration(css, boundary, factor, &mut replacements);
    }
    if replacements.is_empty() {
        return css.to_string();
    }
    replacements.sort_by_key(|(start, _, _)| *start);
    let mut out = String::with_capacity(css.len() + 32);
    let mut cursor = 0;
    for (start, end, replacement) in replacements {
        if start < cursor || end > css.len() || start > end {
            continue;
        }
        out.push_str(&css[cursor..start]);
        out.push_str(&replacement);
        cursor = end;
    }
    out.push_str(&css[cursor..]);
    out
}

fn css_boundaries(css: &str) -> Vec<usize> {
    let bytes = css.as_bytes();
    let mut boundaries = vec![0];
    let mut index = 0;
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    while index < bytes.len() {
        // XHTML style blocks may wrap their CSS in a CDATA section.
        if starts_with_bytes(bytes, index, b"<![CDATA[") {
            index += 9;
            continue;
        }
        if starts_with_bytes(bytes, index, b"]]>") {
            index += 3;
            continue;
        }
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = skip_css_comment(css, index);
                continue;
            }
            b'"' | b'\'' => {
                index = skip_css_string(css, index);
                continue;
            }
            b'\\' => {
                index = skip_css_escape(bytes, index);
                continue;
            }
            b'(' => parentheses += 1,
            b')' => parentheses = parentheses.saturating_sub(1),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'{' | b'}' | b';' if parentheses == 0 && brackets == 0 => {
                boundaries.push(index + 1);
            }
            _ => {}
        }
        index += 1;
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    boundaries
}

fn starts_with_bytes(bytes: &[u8], index: usize, needle: &[u8]) -> bool {
    bytes
        .get(index..index.saturating_add(needle.len()))
        .is_some_and(|window| window == needle)
}

fn parse_font_declaration(
    css: &str,
    boundary: usize,
    factor: f32,
    replacements: &mut Vec<(usize, usize, String)>,
) {
    let mut index = skip_css_trivia(css, boundary);
    let name_start = index;
    index = read_css_ident(css, index);
    let name = &css[name_start..index];
    let is_font_size = name.eq_ignore_ascii_case("font-size");
    let is_font_shorthand = name.eq_ignore_ascii_case("font");
    if !is_font_size && !is_font_shorthand {
        return;
    }
    let colon = skip_css_trivia(css, index);
    if css.as_bytes().get(colon) != Some(&b':') {
        return;
    }
    let value_start = colon + 1;
    let value_end = declaration_value_end(css, value_start);
    let scan_end = if is_font_shorthand {
        find_top_level_slash(css, value_start, value_end)
    } else {
        value_end
    };
    collect_absolute_font_sizes(css, value_start, scan_end, factor, replacements);
}

fn skip_css_trivia(css: &str, mut index: usize) -> usize {
    let bytes = css.as_bytes();
    loop {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if bytes.get(index) == Some(&b'/') && bytes.get(index + 1) == Some(&b'*') {
            index = skip_css_comment(css, index);
            continue;
        }
        break;
    }
    index
}

fn skip_css_comment(css: &str, index: usize) -> usize {
    css[index + 2..]
        .find("*/")
        .map(|offset| index + 2 + offset + 2)
        .unwrap_or(css.len())
}

fn skip_css_string(css: &str, index: usize) -> usize {
    let bytes = css.as_bytes();
    let quote = bytes[index];
    let mut cursor = index + 1;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\\' => cursor = skip_css_escape(bytes, cursor),
            byte if byte == quote => return cursor + 1,
            _ => cursor += 1,
        }
    }
    bytes.len()
}

fn skip_css_escape(bytes: &[u8], index: usize) -> usize {
    if index + 1 < bytes.len() {
        index + 2
    } else {
        bytes.len()
    }
}

fn read_css_ident(css: &str, mut index: usize) -> usize {
    let bytes = css.as_bytes();
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte >= 0x80 {
            index += 1;
        } else {
            break;
        }
    }
    index
}

fn declaration_value_end(css: &str, start: usize) -> usize {
    let bytes = css.as_bytes();
    let mut index = start;
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = skip_css_comment(css, index);
                continue;
            }
            b'"' | b'\'' => {
                index = skip_css_string(css, index);
                continue;
            }
            b'\\' => {
                index = skip_css_escape(bytes, index);
                continue;
            }
            b'(' => parentheses += 1,
            b')' => parentheses = parentheses.saturating_sub(1),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b';' | b'{' | b'}' if parentheses == 0 && brackets == 0 => return index,
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

fn find_top_level_slash(css: &str, start: usize, end: usize) -> usize {
    let bytes = css.as_bytes();
    let mut index = start;
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    while index < end {
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = skip_css_comment(css, index);
                continue;
            }
            b'"' | b'\'' => {
                index = skip_css_string(css, index);
                continue;
            }
            b'\\' => {
                index = skip_css_escape(bytes, index);
                continue;
            }
            b'(' => parentheses += 1,
            b')' => parentheses = parentheses.saturating_sub(1),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'/' if parentheses == 0 && brackets == 0 => return index,
            _ => {}
        }
        index += 1;
    }
    end
}

fn is_absolute_unit(unit: &str) -> bool {
    ABSOLUTE_UNITS
        .iter()
        .any(|candidate| unit.eq_ignore_ascii_case(candidate))
}

fn collect_absolute_font_sizes(
    css: &str,
    start: usize,
    end: usize,
    factor: f32,
    replacements: &mut Vec<(usize, usize, String)>,
) {
    let bytes = css.as_bytes();
    let mut index = start;
    while index < end {
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = skip_css_comment(css, index).min(end);
                continue;
            }
            b'"' | b'\'' => {
                index = skip_css_string(css, index).min(end);
                continue;
            }
            b'\\' => {
                index = skip_css_escape(bytes, index).min(end);
                continue;
            }
            _ => {}
        }
        let Some((number_end, number)) = parse_css_number(css, index, end) else {
            index += 1;
            continue;
        };
        let unit_start = number_end;
        let unit_end = read_css_unit(css, unit_start, end);
        if unit_end > unit_start {
            let unit = &css[unit_start..unit_end];
            if is_absolute_unit(unit) {
                let scaled = number * factor as f64;
                if scaled.is_finite() {
                    replacements.push((
                        index,
                        unit_end,
                        format!("{}{}", format_css_number(scaled), unit),
                    ));
                }
            }
            index = unit_end;
        } else {
            index = number_end.max(index + 1);
        }
    }
}

fn read_css_unit(css: &str, start: usize, end: usize) -> usize {
    let bytes = css.as_bytes();
    let mut index = start;
    while index < end {
        let byte = bytes[index];
        if byte.is_ascii_alphabetic() || byte.is_ascii_digit() || byte == b'-' || byte == b'_' {
            index += 1;
        } else {
            break;
        }
    }
    index
}

fn parse_css_number(css: &str, start: usize, end: usize) -> Option<(usize, f64)> {
    let bytes = css.as_bytes();
    if start >= end {
        return None;
    }
    if start > 0 {
        let previous = bytes[start - 1];
        if previous.is_ascii_alphanumeric()
            || previous == b'_'
            || previous == b'.'
            || previous == b'\\'
            || previous == b'-'
            || previous == b'+'
        {
            return None;
        }
    }
    let mut index = start;
    let first = bytes[index];
    if first == b'+' || first == b'-' {
        if index + 1 >= end {
            return None;
        }
        let next = bytes[index + 1];
        let starts_number = next.is_ascii_digit()
            || (next == b'.' && index + 2 < end && bytes[index + 2].is_ascii_digit());
        if !starts_number {
            return None;
        }
        index += 1;
    } else if first == b'.' {
        if index + 1 >= end || !bytes[index + 1].is_ascii_digit() {
            return None;
        }
    } else if !first.is_ascii_digit() {
        return None;
    }

    let mut saw_digit = false;
    while index < end && bytes[index].is_ascii_digit() {
        index += 1;
        saw_digit = true;
    }
    if index < end && bytes[index] == b'.' {
        index += 1;
        while index < end && bytes[index].is_ascii_digit() {
            index += 1;
            saw_digit = true;
        }
    }
    if !saw_digit {
        return None;
    }
    if index < end && (bytes[index] == b'e' || bytes[index] == b'E') {
        let mut exponent = index + 1;
        if exponent < end && (bytes[exponent] == b'+' || bytes[exponent] == b'-') {
            exponent += 1;
        }
        let digits_start = exponent;
        while exponent < end && bytes[exponent].is_ascii_digit() {
            exponent += 1;
        }
        if exponent > digits_start {
            index = exponent;
        }
    }
    let number = css[start..index].parse::<f64>().ok()?;
    Some((index, number))
}

fn format_css_number(number: f64) -> String {
    if !number.is_finite() {
        return "0".to_string();
    }
    let mut text = format!("{number:.4}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn scales_font_size_but_not_other_pixel_values() {
        let css = "p { margin: 14px; font-size: 14px; padding: 4px; }\n\
                   h1 { font-size: 1.5rem; }\n\
                   h2 { font: italic 700 18px/1.4 serif; }\n\
                   h3 { font: 1em/20px serif; }";
        let scaled = scale_css(css, 1.5);
        assert!(scaled.contains("margin: 14px"));
        assert!(scaled.contains("font-size: 21px"));
        assert!(scaled.contains("padding: 4px"));
        assert!(scaled.contains("font-size: 1.5rem"));
        assert!(scaled.contains("font: italic 700 27px/1.4 serif"));
        assert!(scaled.contains("font: 1em/20px serif"));
    }

    #[test]
    fn scales_absolute_units_inside_math_functions_and_inline_styles() {
        let css = "p { font-size: clamp(12px, 1rem, 2cm) !important; }\n\
                   div { font-size: 14pt; color: #000; }";
        let scaled = scale_css(css, 2.0);
        assert!(scaled.contains("font-size: clamp(24px, 1rem, 4cm) !important"));
        assert!(scaled.contains("font-size: 28pt"));

        let inline = "color: red; font-size: 12px; background: url(x);";
        assert_eq!(
            scale_css(inline, 1.5),
            "color: red; font-size: 18px; background: url(x);"
        );
    }

    #[test]
    fn ignores_comments_strings_and_unrelated_properties() {
        let css = "/* font-size: 14px; */ p { content: \"font-size: 14px\"; font-size: 10px; }\n\
                   div { --font-size: 14px; font-sizes: 14px; }";
        let scaled = scale_css(css, 2.0);
        assert!(scaled.contains("/* font-size: 14px; */"));
        assert!(scaled.contains("content: \"font-size: 14px\""));
        assert!(scaled.contains("font-size: 20px"));
        assert!(scaled.contains("--font-size: 14px"));
        assert!(scaled.contains("font-sizes: 14px"));
    }

    #[test]
    fn scales_inside_at_rules_and_cdata_style_blocks() {
        let css = "@media screen { p { font-size: 12px; } }\n\
                   @supports (font-size: 14px) { p { font-size: 10px; } }";
        let scaled = scale_css(css, 1.5);
        assert!(scaled.contains("@media screen { p { font-size: 18px; } }"));
        assert!(scaled.contains("@supports (font-size: 14px) { p { font-size: 15px; } }"));

        let html = "<style><![CDATA[.x { font-size: 14px; }]]></style>";
        let scaled = scale_html(html, 1.5);
        assert!(scaled.contains("<style><![CDATA[.x { font-size: 21px; }]]></style>"));
    }

    #[test]
    fn scales_style_elements_and_inline_attributes_but_skips_reader_css() {
        let html = "<html><head><style>p { font-size: 14px; }</style>\
                    <style>/* ebla-reader-overrides */ p { font-size: 14px; }</style></head>\
                    <body><p style='font-size: 12px'>Text</p>\
                    <p class=\"x\">Untouched</p></body></html>";
        let scaled = scale_html(html, 1.5);
        assert!(scaled.contains("<style>p { font-size: 21px; }</style>"));
        assert!(scaled.contains("<style>/* ebla-reader-overrides */ p { font-size: 14px; }</style>"));
        assert!(scaled.contains("<p style='font-size: 18px'>Text</p>"));
        assert!(scaled.contains("<p class=\"x\">Untouched</p>"));
    }

    #[test]
    fn html_scanning_skips_scripts_comments_and_preserves_markup() {
        let html = "<!-- <style>p { font-size: 14px; }</style> -->\
                    <script>const x = '<style>p { font-size: 14px; }</style>';</script>\
                    <title>font-size: 14px</title>\
                    <div style=\"font-size: 10px\">x</div>";
        let scaled = scale_html(html, 2.0);
        assert!(scaled.contains("<!-- <style>p { font-size: 14px; }</style> -->"));
        assert!(scaled.contains("<script>const x = '<style>p { font-size: 14px; }</style>';</script>"));
        assert!(scaled.contains("<title>font-size: 14px</title>"));
        assert!(scaled.contains("<div style=\"font-size: 20px\">x</div>"));
    }

    #[test]
    fn css_reader_marker_is_defined() {
        assert!(READER_CSS_MARKER.contains("ebla-reader"));
    }

    struct StaticCssProvider {
        body: &'static str,
    }

    impl NetProvider for StaticCssProvider {
        fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
            handler.bytes(request.url.to_string(), Bytes::from_static(self.body.as_bytes()));
        }
    }

    struct Capture {
        result: Arc<Mutex<Option<String>>>,
    }

    impl NetHandler for Capture {
        fn bytes(self: Box<Self>, _resolved_url: String, bytes: Bytes) {
            *self.result.lock().unwrap() = Some(String::from_utf8(bytes.to_vec()).unwrap());
        }
    }

    #[test]
    fn stylesheet_resources_are_scaled_and_other_resources_pass_through() {
        let provider = resources(
            Arc::new(StaticCssProvider {
                body: "p { font-size: 10px; }",
            }),
            1.5,
        );
        let capture = Arc::new(Mutex::new(None));
        provider.fetch(
            1,
            Request::get(Url::parse("https://ebla.local/1/style.css").unwrap()),
            Box::new(Capture {
                result: capture.clone(),
            }),
        );
        assert_eq!(capture.lock().unwrap().as_deref(), Some("p { font-size: 15px; }"));

        let capture = Arc::new(Mutex::new(None));
        provider.fetch(
            1,
            Request::get(Url::parse("https://ebla.local/1/image.png").unwrap()),
            Box::new(Capture {
                result: capture.clone(),
            }),
        );
        assert_eq!(
            capture.lock().unwrap().as_deref(),
            Some("p { font-size: 10px; }")
        );
    }
}
