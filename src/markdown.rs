use comrak::nodes::NodeValue;
use comrak::{Anchorizer, Arena, Options, markdown_to_html, parse_document};

#[derive(Clone, Debug, PartialEq)]
pub struct MarkdownHeading {
    pub level: u8,
    pub title: String,
    pub id: String,
}

#[derive(Clone, Debug)]
pub struct MarkdownConversion {
    /// HTML fragment produced from the Markdown source.
    pub html: String,
    pub headings: Vec<MarkdownHeading>,
}

fn options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.extension.autolink = true;
    options.extension.tasklist = true;
    options.extension.footnotes = true;
    // An empty prefix makes comrak write an `id` on every heading.
    options.extension.header_id_prefix = Some(String::new());
    options.render.r#unsafe = true;
    options
}

pub fn convert(markdown: &str) -> MarkdownConversion {
    let options = options();
    let html = markdown_to_html(markdown, &options);

    // Walk the AST in document order with the same anchorizer the renderer
    // uses, so the table of contents links to the ids comrak writes.
    let arena = Arena::new();
    let root = parse_document(&arena, markdown, &options);
    let mut anchorizer = Anchorizer::new();
    let mut headings = Vec::new();
    for node in root.descendants() {
        if let NodeValue::Heading(heading) = &node.data().value {
            let title = node.collect_text();
            let id = anchorizer.anchorize(&title);
            headings.push(MarkdownHeading {
                level: heading.level,
                title,
                id,
            });
        }
    }

    MarkdownConversion { html, headings }
}

fn escape_html_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Wrap a Markdown HTML fragment in a standalone document with the reader
/// stylesheet in the head.
pub fn document_html(body_html: &str, title: &str, reader_css: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{}</title><style>{}</style></head><body>{}</body></html>",
        escape_html_text(title),
        reader_css,
        body_html
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gfm_tables_and_footnotes_render() {
        let md = "| a | b |\n|---|---|\n| 1 | 2 |\n\nHi[^1].\n\n[^1]: note\n";
        let out = convert(md);
        assert!(out.html.contains("<table>"));
        assert!(out.html.contains("footnote-ref"));
    }

    #[test]
    fn headings_get_ids_that_match_the_toc() {
        let out = convert("# Hello, World!\n\n## Duplicate\n\n## Duplicate\n");
        assert_eq!(out.headings[0].title, "Hello, World!");
        assert_eq!(out.headings[0].id, "hello-world");
        assert_eq!(out.headings[2].id, "duplicate-1");
        for heading in &out.headings {
            assert!(
                out.html.contains(&format!("id=\"{}\"", heading.id)),
                "missing id {} in {}",
                heading.id,
                out.html
            );
        }
    }

    #[test]
    fn raw_html_is_passed_through() {
        let out = convert("<div class=\"x\">raw</div>\n");
        assert!(out.html.contains("<div class=\"x\">raw</div>"));
    }
}
