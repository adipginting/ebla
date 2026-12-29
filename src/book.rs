use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use percent_encoding::percent_decode_str;
use rbook::Epub;
use rbook::epub::rewrite::{EpubRewriteOptions, PathRewrite};
use url::Url;

use crate::markdown;
use crate::markdown::toggle_task_checkbox_in;

pub const BOOK_HOST: &str = "ebla.local";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocEntry {
    pub title: String,
    pub depth: usize,
    pub chapter: usize,
    pub anchor: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Chapter {
    /// Container path for EPUB chapters, `document.html` for Markdown.
    pub href: String,
    pub url: String,
}

enum Format {
    Markdown { html_body: String },
    Epub { epub: Arc<Epub>, rewrite_prefix: String },
}

#[derive(Debug, thiserror::Error)]
pub enum BookError {
    #[error("could not read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Unsupported(String),
    #[error("could not open EPUB: {0}")]
    Epub(String),
    #[error("chapter {0} is not available")]
    MissingChapter(usize),
    #[error("could not read chapter content: {0}")]
    Content(String),
}

pub struct Book {
    pub id: u64,
    pub path: PathBuf,
    pub title: String,
    format: Format,
    pub chapters: Vec<Chapter>,
    pub toc: Vec<TocEntry>,
    pub resources: Arc<dyn NetProvider>,
}

impl Book {
    pub fn load(path: impl AsRef<Path>, id: u64) -> Result<Self, BookError> {
        let path = path.as_ref();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match ext.as_str() {
            "md" | "markdown" => Self::load_markdown(path, id),
            "epub" => Self::load_epub(path, id),
            other => Err(BookError::Unsupported(format!(
                "{} is not a supported format (expected .md, .markdown, or .epub)",
                if other.is_empty() { "this file" } else { other }
            ))),
        }
    }

    fn load_markdown(path: &Path, id: u64) -> Result<Self, BookError> {
        let source = fs::read_to_string(path).map_err(|source| BookError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let conversion = markdown::convert(&source);
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled")
            .to_string();
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let canonical_root = dir.canonicalize().unwrap_or_else(|_| dir.clone());
        let base = format!("https://{BOOK_HOST}/{id}/");
        let url = format!("{base}document.html");

        let toc = conversion
            .headings
            .iter()
            .map(|heading| TocEntry {
                title: heading.title.trim().to_string(),
                depth: heading.level.saturating_sub(1) as usize,
                chapter: 0,
                anchor: Some(heading.id.clone()),
            })
            .filter(|entry| !entry.title.is_empty())
            .collect();

        let resources = Arc::new(MarkdownResources {
            id,
            root: dir,
            canonical_root,
        });

        Ok(Self {
            id,
            path: path.to_path_buf(),
            title,
            format: Format::Markdown {
                html_body: conversion.html,
            },
            chapters: vec![Chapter {
                href: "document.html".to_string(),
                url,
            }],
            toc,
            resources,
        })
    }

    pub fn is_markdown(&self) -> bool {
        matches!(self.format, Format::Markdown { .. })
    }

    /// For Markdown books, toggle the checkbox rendered (in document order)
    /// at `ordinal` in the source file and return the rewritten source.
    /// EPUB books are read-only and return `None`.
    pub fn toggle_task_checkbox(
        &self,
        ordinal: usize,
        checked: bool,
    ) -> Option<Result<String, BookError>> {
        if !self.is_markdown() {
            return None;
        }
        Some((|| {
            let source = fs::read_to_string(&self.path).map_err(|source| BookError::Io {
                path: self.path.clone(),
                source,
            })?;
            toggle_task_checkbox_in(&source, ordinal, checked)
                .map_err(BookError::Content)
        })())
    }

    fn load_epub(path: &Path, id: u64) -> Result<Self, BookError> {
        let epub = Epub::open(path).map_err(|err| BookError::Epub(err.to_string()))?;
        if epub.contains_resource("/META-INF/rights.xml")
            || epub.contains_resource("/META-INF/license.lcpl")
            || epub.contains_resource("/META-INF/sinf.xml")
        {
            return Err(BookError::Unsupported(
                "this EPUB is encrypted; DRM-protected books are not supported".to_string(),
            ));
        }
        if epub.contains_resource("/META-INF/encryption.xml") {
            let bytes = epub
                .read_resource_bytes("/META-INF/encryption.xml")
                .map_err(|err| BookError::Epub(err.to_string()))?;
            let xml = std::str::from_utf8(&bytes).map_err(|_| {
                BookError::Unsupported(
                    "this EPUB has malformed encryption metadata; it cannot be read safely"
                        .to_string(),
                )
            })?;
            let encrypted = encryption_requires_drm(xml).map_err(|_| {
                BookError::Unsupported(
                    "this EPUB has malformed encryption metadata; it cannot be read safely"
                        .to_string(),
                )
            })?;
            if encrypted {
                return Err(BookError::Unsupported(
                    "this EPUB is encrypted; DRM-protected books are not supported".to_string(),
                ));
            }
        }
        let epub = Arc::new(epub);

        let title = epub
            .metadata()
            .title()
            .map(|t| t.value().to_string())
            .filter(|t| !t.trim().is_empty())
            .or_else(|| path.file_stem().and_then(|s| s.to_str()).map(str::to_string))
            .unwrap_or_else(|| "Untitled".to_string());

        let base = format!("https://{BOOK_HOST}/{id}/");
        let rewrite_prefix = base.clone();
        let mut chapters = Vec::new();
        for spine_entry in epub.spine().iter() {
            let Some(entry) = spine_entry.manifest_entry() else {
                continue;
            };
            let href = entry.href().as_str().to_string();
            let media_type = entry.media_type();
            let lower = href.to_ascii_lowercase();
            let is_html = media_type.contains("html")
                || lower.ends_with(".xhtml")
                || lower.ends_with(".html")
                || lower.ends_with(".htm");
            if !is_html {
                continue;
            }
            let url = format!("{base}{}", href.trim_start_matches('/'));
            chapters.push(Chapter { href, url });
        }

        if chapters.is_empty() {
            return Err(BookError::Epub(
                "the EPUB has no reflowable XHTML content in its spine".to_string(),
            ));
        }

        let chapter_by_href: HashMap<String, usize> = chapters
            .iter()
            .enumerate()
            .map(|(index, chapter)| (chapter.href.clone(), index))
            .collect();
        let chapter_by_decoded: HashMap<String, usize> = chapters
            .iter()
            .enumerate()
            .map(|(index, chapter)| {
                (
                    percent_decode_str(&chapter.href)
                        .decode_utf8_lossy()
                        .into_owned(),
                    index,
                )
            })
            .collect();

        let mut toc = Vec::new();
        if let Some(root) = epub.toc().contents() {
            for entry in root.flatten() {
                let Some(href) = entry.href() else {
                    continue;
                };
                let path = href.path();
                let raw = path.as_str().to_string();
                let decoded = path.decode().into_owned();
                let Some(&chapter) = chapter_by_href
                    .get(&raw)
                    .or_else(|| chapter_by_decoded.get(&decoded))
                else {
                    continue;
                };
                let title = entry.label().trim().to_string();
                if title.is_empty() {
                    continue;
                }
                toc.push(TocEntry {
                    title,
                    depth: entry.depth().saturating_sub(1),
                    chapter,
                    anchor: href.fragment().map(str::to_string),
                });
            }
        }

        if toc.is_empty() {
            toc = chapters
                .iter()
                .enumerate()
                .map(|(index, chapter)| TocEntry {
                    title: chapter
                        .href
                        .rsplit('/')
                        .next()
                        .unwrap_or(&chapter.href)
                        .trim_end_matches(".xhtml")
                        .trim_end_matches(".html")
                        .trim_end_matches(".htm")
                        .to_string(),
                    depth: 0,
                    chapter: index,
                    anchor: None,
                })
                .collect();
        }

        let resources = Arc::new(EpubResources {
            id,
            epub: epub.clone(),
        });

        Ok(Self {
            id,
            path: path.to_path_buf(),
            title,
            format: Format::Epub {
                epub,
                rewrite_prefix,
            },
            chapters,
            toc,
            resources,
        })
    }

    pub fn chapter_count(&self) -> usize {
        self.chapters.len()
    }

    pub fn extension(&self) -> &'static str {
        match self.format {
            Format::Markdown { .. } => "md",
            Format::Epub { .. } => "epub",
        }
    }

    pub fn chapter_html(&self, index: usize, reader_css: &str) -> Result<String, BookError> {
        let chapter = self
            .chapters
            .get(index)
            .ok_or(BookError::MissingChapter(index))?;
        match &self.format {
            Format::Markdown { html_body, .. } => Ok(markdown::document_html(
                html_body,
                &self.title,
                reader_css,
            )),
            Format::Epub {
                epub,
                rewrite_prefix,
            } => {
                let rewrite = EpubRewriteOptions::new()
                    .rewrite_paths(PathRewrite::prefix(rewrite_prefix.clone()))
                    .inject_css(reader_css.to_string());
                let entry = epub
                    .manifest()
                    .by_href(&chapter.href)
                    .ok_or_else(|| BookError::Content("chapter is missing from the manifest".into()))?;
                entry
                    .read_str_with(&rewrite)
                    .map_err(|err| BookError::Content(err.to_string()))
            }
        }
    }
}

fn parse_data_url(url: &Url) -> Option<Vec<u8>> {
    if url.scheme() != "data" {
        return None;
    }
    let data = data_url::DataUrl::process(url.as_str()).ok()?;
    let (bytes, _) = data.decode_to_vec().ok()?;
    Some(bytes)
}

/// Classify an EPUB `encryption.xml` document. Obfuscating fonts is legitimate,
/// so only content encryption or an unrecognized scheme counts as DRM.
fn encryption_requires_drm(xml: &str) -> Result<bool, roxmltree::Error> {
    let document = roxmltree::Document::parse(xml)?;
    const FONT_OBFUSCATION: [&str; 2] = [
        "http://www.idpf.org/2008/embedding",
        "http://ns.adobe.com/pdf/enc#RC",
    ];
    for encrypted in document.descendants().filter(|node| {
        node.is_element() && node.tag_name().name() == "EncryptedData"
    }) {
        let algorithm = encrypted
            .descendants()
            .find(|node| node.is_element() && node.tag_name().name() == "EncryptionMethod")
            .and_then(|node| node.attribute("Algorithm"))
            .unwrap_or_default();
        let uris = encrypted
            .descendants()
            .filter(|node| node.is_element() && node.tag_name().name() == "CipherReference")
            .filter_map(|node| node.attribute("URI"));
        let font_only = FONT_OBFUSCATION.contains(&algorithm);
        for uri in uris {
            if !font_only || !uri_is_font(uri) {
                return Ok(true);
            }
        }
        if !font_only {
            return Ok(true);
        }
    }
    Ok(false)
}

fn uri_is_font(uri: &str) -> bool {
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    let extension = path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        extension.as_str(),
        "ttf" | "otf" | "ttc" | "woff" | "woff2" | "eot"
    )
}

/// Pull the path inside the book from a `https://ebla.local/<id>/...` URL.
fn book_path(url: &Url, id: u64) -> Option<String> {
    if url.scheme() != "https" || url.host_str() != Some(BOOK_HOST) {
        return None;
    }
    let prefix = format!("/{id}/");
    let rest = url.path().strip_prefix(&prefix)?;
    let decoded = percent_decode_str(rest).decode_utf8().ok()?;
    Some(decoded.into_owned())
}

struct EpubResources {
    id: u64,
    epub: Arc<Epub>,
}

impl NetProvider for EpubResources {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url.clone();
        let url_string = url.to_string();
        if let Some(bytes) = parse_data_url(&url) {
            handler.bytes(url_string, Bytes::from(bytes));
            return;
        }
        let Some(path) = book_path(&url, self.id) else {
            handler.error(url_string, "blocked resource".to_string());
            return;
        };
        let archive_path = format!("/{path}");
        match self.epub.read_resource_bytes(&archive_path) {
            Ok(bytes) => handler.bytes(url_string, Bytes::from(bytes)),
            Err(err) => handler.error(url_string, err.to_string()),
        }
    }
}

struct MarkdownResources {
    id: u64,
    root: PathBuf,
    canonical_root: PathBuf,
}

fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(path)
}

impl NetProvider for MarkdownResources {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url.clone();
        let url_string = url.to_string();
        if let Some(bytes) = parse_data_url(&url) {
            handler.bytes(url_string, Bytes::from(bytes));
            return;
        }
        let Some(path) = book_path(&url, self.id) else {
            handler.error(url_string, "blocked resource".to_string());
            return;
        };
        let Some(candidate) = safe_join(&self.root, &path) else {
            handler.error(url_string, "blocked resource".to_string());
            return;
        };
        let Ok(canonical) = candidate.canonicalize() else {
            handler.error(url_string, "resource not found".to_string());
            return;
        };
        if !canonical.starts_with(&self.canonical_root) {
            handler.error(url_string, "blocked resource".to_string());
            return;
        }
        match fs::read(&canonical) {
            Ok(bytes) => handler.bytes(url_string, Bytes::from(bytes)),
            Err(err) => handler.error(url_string, err.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_book_urls_are_resolved() {
        let own = Url::parse("https://ebla.local/7/EPUB/images/pic.png").unwrap();
        assert_eq!(book_path(&own, 7).as_deref(), Some("EPUB/images/pic.png"));
        assert_eq!(book_path(&own, 8), None);
        let remote = Url::parse("https://example.com/EPUB/images/pic.png").unwrap();
        assert_eq!(book_path(&remote, 7), None);
    }

    #[test]
    fn markdown_resources_stay_inside_the_document_directory() {
        let root = Path::new("/tmp/ebla-test-root");
        assert!(safe_join(root, "images/pic.png").is_some());
        assert!(safe_join(root, "../secret.png").is_none());
        assert!(safe_join(root, "/etc/passwd").is_none());
    }

    #[test]
    fn a_broken_epub_is_an_error_not_a_panic() {
        let mut path = std::env::temp_dir();
        path.push(format!("ebla-broken-{}.epub", std::process::id()));
        std::fs::write(&path, b"this is not a zip archive").unwrap();
        let result = Book::load(&path, 1);
        let _ = std::fs::remove_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn font_obfuscation_is_not_drm() {
        let xml = r#"
            <encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
              <EncryptedData xmlns="http://www.w3.org/2001/04/xmlenc#">
                <EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/>
                <CipherData><CipherReference URI="OEBPS/Fonts/book.otf"/></CipherData>
              </EncryptedData>
            </encryption>
        "#;
        assert!(!encryption_requires_drm(xml).unwrap());
    }

    #[test]
    fn content_encryption_is_detected_as_drm() {
        let xml = r#"
            <encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
              <EncryptedData xmlns="http://www.w3.org/2001/04/xmlenc#">
                <EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes128-cbc"/>
                <CipherData><CipherReference URI="OEBPS/Text/chapter1.xhtml"/></CipherData>
              </EncryptedData>
            </encryption>
        "#;
        assert!(encryption_requires_drm(xml).unwrap());
    }

    #[test]
    fn malformed_encryption_metadata_is_an_error() {
        assert!(encryption_requires_drm("<encryption>").is_err());
    }
}
