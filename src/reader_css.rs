use crate::state::{READING_FONT_SIZE_DEFAULT, Settings};

// Reader-surface tokens from DESIGN.md.
const LIGHT_BACKGROUND: &str = "#FAF7F0";
const LIGHT_FOREGROUND: &str = "#2B2822";
const LIGHT_ACCENT: &str = "#8A4E31";
const DARK_BACKGROUND: &str = "#16140F";
const DARK_FOREGROUND: &str = "#EAE4D7";
const DARK_ACCENT: &str = "#E9B49A";

const DEFAULT_READING_STACK: &str = "\"Literata\", \"Noto Serif\", Georgia, serif";
const MONO_STACK: &str = "\"JetBrains Mono\", \"DejaVu Sans Mono\", monospace";

/// Marks the injected reader stylesheet so font-size preprocessing leaves the
/// reader's own overrides unchanged.
pub const READER_CSS_MARKER: &str = "/* ebla-reader-overrides */";

fn css_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' | '\t' => out.push(' '),
            ch if ch.is_control() => {}
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// The stylesheet injected after the book's own CSS. It carries the reader
/// overrides agreed in REQUIREMENTS.md: theme colors, base font family,
/// font-size scale, and line height. Column width is the layout viewport.
/// Absolute font sizes in book CSS are scaled separately by the font-scale
/// preprocessing pass.
pub fn reader_css(settings: &Settings, dark: bool) -> String {
    let (background, foreground, accent) = if dark {
        (DARK_BACKGROUND, DARK_FOREGROUND, DARK_ACCENT)
    } else {
        (LIGHT_BACKGROUND, LIGHT_FOREGROUND, LIGHT_ACCENT)
    };
    let family_stack = match settings.font_family.as_deref() {
        Some(family) if !family.trim().is_empty() => format!(
            "{}, \"Noto Serif\", Georgia, serif",
            css_string(family.trim())
        ),
        _ => DEFAULT_READING_STACK.to_string(),
    };
    let font_size = settings.font_size;
    let line_height = settings.line_height;
    let scheme = if dark { "dark" } else { "light" };

    format!(
        "{READER_CSS_MARKER}\n\
         html {{ font-size: {font_size}px !important; color-scheme: {scheme}; }}\n\
         html, body {{ background-color: {background} !important; }}\n\
         body {{ color: {foreground} !important; font-size: 1rem !important; line-height: {line_height} !important; }}\n\
         body, body * {{ font-family: {family_stack} !important; }}\n\
         body * {{ color: {foreground} !important; }}\n\
         body a, body a * {{ color: {accent} !important; }}\n\
         body p, body li, body dd, body dt, body blockquote {{ line-height: {line_height} !important; }}\n\
         code, pre, kbd, samp {{ font-family: {MONO_STACK} !important; }}\n\
         body input.task-list-item-checkbox, body input[type=\"checkbox\"] {{ vertical-align: middle; margin: 0 0.4em 0 0; position: relative; top: -0.05em; }}\n"
    )
}

/// Multiplier applied to absolute font sizes in book CSS, relative to the
/// default reading size.
pub fn font_scale(settings: &Settings) -> f32 {
    if !settings.font_size.is_finite() {
        return 1.0;
    }
    (settings.font_size / READING_FONT_SIZE_DEFAULT).clamp(0.5, 3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_escaped_into_css() {
        let settings = Settings {
            font_family: Some("Evil\"; color: red; \"".into()),
            ..Settings::default()
        };
        let css = reader_css(&settings, false);
        assert!(css.contains("font-family: \"Evil\\\"; color: red; \\\"\""));
        assert!(css.contains("#FAF7F0"));
    }

    #[test]
    fn dark_theme_uses_dark_tokens() {
        let css = reader_css(&Settings::default(), true);
        assert!(css.contains(DARK_BACKGROUND));
        assert!(css.contains(DARK_ACCENT));
        assert!(css.contains("color-scheme: dark"));
    }

    #[test]
    fn task_list_checkboxes_are_centered_against_their_text() {
        let css = reader_css(&Settings::default(), false);
        assert!(css.contains("input.task-list-item-checkbox"));
        assert!(css.contains("vertical-align: middle"));
    }

    #[test]
    fn css_is_marked_and_font_scale_uses_the_default_baseline() {
        let mut settings = Settings::default();
        assert!(reader_css(&settings, false).contains(READER_CSS_MARKER));
        assert_eq!(font_scale(&settings), 1.0);
        settings.font_size = 27.0;
        assert_eq!(font_scale(&settings), 1.5);
    }
}
