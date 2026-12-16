use ebla::book::{Book, BookError};
use ebla::reader::ReaderLayout;
use ebla::reader_css::reader_css;
use ebla::render::{ChapterRenderer, RenderParams};
use ebla::state::Settings;
use std::fs;
use std::path::PathBuf;

fn fixture() -> String {
    format!("{}/tests/fixtures/mini.epub", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn epub_metadata_spine_and_toc() {
    let book = Book::load(fixture(), 42).unwrap();
    assert_eq!(book.title, "Mini Book");
    assert_eq!(book.chapter_count(), 2);
    let titles: Vec<&str> = book.toc.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["One", "One A", "Two"]);
    assert_eq!(book.toc[0].chapter, 0);
    assert_eq!(book.toc[1].chapter, 0);
    assert_eq!(book.toc[1].depth, 1);
    assert_eq!(book.toc[1].anchor.as_deref(), Some("sub"));
    assert_eq!(book.toc[2].chapter, 1);
}

#[test]
fn epub_chapter_paths_are_rewritten_and_reader_css_is_injected() {
    let book = Book::load(fixture(), 42).unwrap();
    let css = reader_css(&Settings::default(), false);
    let html = book.chapter_html(0, &css).unwrap();
    assert!(
        html.contains("https://ebla.local/42/OEBPS/style.css"),
        "{html}"
    );
    assert!(html.contains("https://ebla.local/42/OEBPS/images/dot.svg"));
    assert!(html.contains("#FAF7F0"));
}

#[test]
fn epub_chapter_renders_to_a_bitmap() {
    let book = Book::load(fixture(), 42).unwrap();
    let css = reader_css(&Settings::default(), false);
    let html = book.chapter_html(0, &css).unwrap();
    let mut renderer = ChapterRenderer::new(
        &html,
        &book.chapters[0].url,
        true,
        RenderParams {
            width: 480.0,
            height: 320.0,
            scale: 1.0,
            dark: false,
        },
        book.resources.clone(),
    )
    .unwrap();
    assert!(renderer.content_height() > 0.0);
    let image = renderer.render_slice(0).unwrap();
    assert_eq!(image.size(0).width.0, 480);
    assert_eq!(image.size(0).height.0, 320);
}

#[test]
fn epub_toc_anchors_resolve_inside_chapters() {
    let book = Book::load(fixture(), 42).unwrap();
    let settings = Settings::default();
    let layout = ReaderLayout::build(&book, &settings, false, 480.0, 100.0, 1.0).unwrap();
    let one_a = layout.anchor_offset(0, "sub").unwrap();
    assert!(one_a > 20.0, "anchor offset was {one_a}");
    let two = layout.anchor_offset(1, "two").unwrap();
    assert!(two < one_a, "expected 'sub' to sit below 'two'; got {one_a} and {two}");
}

#[test]
fn drm_epubs_are_rejected_while_font_obfuscation_loads() {
    let fixtures = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    for name in [
        "drm-content.epub",
        "drm-lcp.epub",
        "drm-rights.epub",
        "drm-sinf.epub",
        "drm-malformed.epub",
    ] {
        let path = format!("{fixtures}/{name}");
        match Book::load(&path, 1) {
            Err(BookError::Unsupported(message)) => {
                assert!(!message.is_empty(), "{name} should explain the refusal");
            }
            Err(other) => panic!("{name}: expected Unsupported, got {other}"),
            Ok(_) => panic!("{name}: unexpectedly opened"),
        }
    }

    let book = Book::load(format!("{fixtures}/drm-font.epub"), 1).unwrap();
    assert_eq!(book.chapter_count(), 2);
}

#[test]
fn absolute_book_font_sizes_follow_the_reader_setting() {
    let dir = std::env::temp_dir().join(format!(
        "ebla-font-scale-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    let path: PathBuf = dir.join("fixed.md");
    fs::write(
        &path,
        "<style>\n.fixed-size { font-size: 20px; }\n</style>\n\n\
         <p class=\"fixed-size\">First fixed-size paragraph.</p>\n\n\
         <p class=\"fixed-size\">Second fixed-size paragraph.</p>\n",
    )
    .unwrap();

    let book = Book::load(&path, 1).unwrap();
    let small = ReaderLayout::build(&book, &Settings::default(), false, 480.0, 300.0, 1.0).unwrap();
    let large_settings = Settings {
        font_size: 27.0,
        ..Settings::default()
    };
    let large =
        ReaderLayout::build(&book, &large_settings, false, 480.0, 300.0, 1.0).unwrap();
    assert!(
        large.total_height > small.total_height + 20.0,
        "absolute px font sizes did not scale: {} -> {}",
        small.total_height,
        large.total_height
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn absolute_font_sizes_in_external_stylesheets_follow_the_setting() {
    let fixtures = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let book = Book::load(format!("{fixtures}/fixed-font.epub"), 1).unwrap();
    let small = ReaderLayout::build(&book, &Settings::default(), false, 480.0, 300.0, 1.0).unwrap();
    let mut large_settings = Settings::default();
    large_settings.font_size = 27.0;
    let large =
        ReaderLayout::build(&book, &large_settings, false, 480.0, 300.0, 1.0).unwrap();
    assert!(
        large.total_height > small.total_height + 20.0,
        "external stylesheet px font sizes did not scale: {} -> {}",
        small.total_height,
        large.total_height
    );
}
