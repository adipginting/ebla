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

/// Byte offset of the `[` in the checkbox (`[ ]` / `[x]`) of the `ordinal`-th
/// task list item in `source`, in the same document order comrak renders
/// checkboxes. Fenced code blocks, blockquote markers and hyphen thematic
/// breaks are skipped so their lines cannot be mistaken for task items.
pub fn task_checkbox_bracket_offset(source: &str, ordinal: usize) -> Option<usize> {
    let mut offset = 0usize;
    let mut fence: Option<(u8, usize)> = None;
    let mut seen = 0usize;
    for line in source.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let indent = trimmed.bytes().take_while(|b| *b == b' ').count();
        let body = &trimmed[indent..];
        if let Some((ch, len)) = fence {
            if body.bytes().take_while(|b| *b == ch).count() >= len
                && body.bytes().skip_while(|b| *b == ch).all(|b| b == b' ' || b == b'\t')
            {
                fence = None;
            }
            continue;
        }
        match body.bytes().next() {
            Some(b'`') | Some(b'~') => {
                let ch = body.as_bytes()[0];
                let len = body.bytes().take_while(|b| *b == ch).count();
                if len >= 3 {
                    fence = Some((ch, len));
                    continue;
                }
            }
            _ => {}
        }
        // Strip any blockquote prefix layers (`> `), then up to 3 spaces.
        let mut content = body;
        let mut content_offset = line_start + indent;
        loop {
            if let Some(rest) = content.strip_prefix('>') {
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                content_offset += content.len() - rest.len();
                content = rest;
            } else {
                break;
            }
        }
        let list_indent = content.bytes().take_while(|b| *b == b' ').count();
        let content = &content[list_indent..];
        content_offset += list_indent;
        // A list marker is `-`/`*`/`+` or `N.`/`N)` followed by a space/tab.
        // A line of three or more hyphens is a thematic break, not a list.
        let marker_len = {
            let bytes = content.as_bytes();
            match bytes {
                [b'-' | b'*' | b'+', b' ' | b'\t', ..] => {
                    if bytes[0] == b'-'
                        && content
                            .trim_end_matches(['\r', '\n'])
                            .bytes()
                            .all(|b| b == b'-' || b == b' ')
                    {
                        None
                    } else {
                        Some(1usize)
                    }
                }
                _ => {
                    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
                    if digits > 0
                        && digits < 10
                        && matches!(bytes.get(digits), Some(b'.' | b')'))
                        && matches!(bytes.get(digits + 1), Some(b' ' | b'\t'))
                    {
                        Some(digits + 1)
                    } else {
                        None
                    }
                }
            }
        };
        let Some(marker_len) = marker_len else {
            continue;
        };
        let after_marker = &content[marker_len + 1..];
        let box_offset = after_marker.len() - after_marker.trim_start_matches(' ').len();
        let task = &after_marker[box_offset..];
        let bytes = task.as_bytes();
        if bytes.len() >= 3
            && bytes[0] == b'['
            && bytes[2] == b']'
            && matches!(bytes[1], b' ' | b'x' | b'X')
        {
            let rest = &bytes[3..];
            if rest.is_empty() || rest[0] == b' ' || rest[0] == b'\t' {
                if seen == ordinal {
                    return Some(content_offset + marker_len + 1 + box_offset);
                }
                seen += 1;
            }
        }
    }
    None
}

/// Rewrite the `ordinal`-th task list item's checkbox in `source` to the
/// given checked state, preserving every other byte.
pub fn toggle_task_checkbox_in(
    source: &str,
    ordinal: usize,
    checked: bool,
) -> Result<String, String> {
    let bracket = task_checkbox_bracket_offset(source, ordinal)
        .ok_or_else(|| "could not find the task list item in the source file".to_string())?;
    let mut out = source.to_string();
    let replacement = if checked { 'x' } else { ' ' };
    // The offset points at the `[`; the state character sits inside it.
    out.replace_range(bracket + 1..bracket + 2, &replacement.to_string());
    Ok(out)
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

    #[test]
    fn task_checkbox_offsets_follow_document_order() {
        let source = "# Tasks\n\n- [ ] one\n- [x] two\n  - [ ] nested\n- [ ] three\n";
        let first = task_checkbox_bracket_offset(source, 0).unwrap();
        assert_eq!(&source[first..first + 3], "[ ]");
        let second = task_checkbox_bracket_offset(source, 1).unwrap();
        assert_eq!(&source[second..second + 3], "[x]");
        let nested = task_checkbox_bracket_offset(source, 2).unwrap();
        assert_eq!(&source[nested..nested + 3], "[ ]");
        assert!(nested > second);
        assert!(task_checkbox_bracket_offset(source, 3).is_some());
        assert!(task_checkbox_bracket_offset(source, 4).is_none());
    }

    #[test]
    fn task_checkbox_offsets_skip_code_and_rules() {
        let source = "```md\n- [ ] not a task\n```\n\n---\n\n- [ ] real\n";
        let bracket = task_checkbox_bracket_offset(source, 0).unwrap();
        assert_eq!(&source[bracket..bracket + 3], "[ ]");
        assert_eq!(&source[..bracket], "```md\n- [ ] not a task\n```\n\n---\n\n- ");
        assert!(task_checkbox_bracket_offset(source, 1).is_none());
    }

    #[test]
    fn task_checkbox_bracket_offsets_survive_blockquotes() {
        let source = "> - [ ] quoted\n";
        let bracket = task_checkbox_bracket_offset(source, 0).unwrap();
        assert_eq!(&source[bracket..bracket + 3], "[ ]");
    }

    #[test]
    fn toggle_task_checkbox_preserves_other_bytes() {
        let source = "- [ ] one\n- [x] two\n";
        assert_eq!(
            toggle_task_checkbox_in(source, 0, true).unwrap(),
            "- [x] one\n- [x] two\n"
        );
        assert_eq!(
            toggle_task_checkbox_in(source, 1, false).unwrap(),
            "- [ ] one\n- [x] two\n".replace("- [x] two", "- [ ] two")
        );
        assert!(toggle_task_checkbox_in(source, 9, true).is_err());
    }

    #[test]
    fn checkbox_count_matches_comrak_output() {
        let source = "- [ ] one\n- [X] two\n1. [ ] ordered\n";
        let out = convert(source);
        let rendered = out.html.matches("type=\"checkbox\"").count();
        assert_eq!(rendered, 3);
        // Upper-case X is still a completed checkbox and must be found.
        let bracket = task_checkbox_bracket_offset(source, 1).unwrap();
        assert_eq!(&source[bracket..bracket + 3], "[X]");
        let ordered = task_checkbox_bracket_offset(source, 2).unwrap();
        assert_eq!(&source[ordered..ordered + 3], "[ ]");
        assert_eq!(&source[..ordered], "- [ ] one\n- [X] two\n1. ");
    }
}
