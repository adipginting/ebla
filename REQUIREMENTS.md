# ebla — Requirements (v1, frozen 2026-12-16)

ebla is a read-only, local desktop e-book reader built in Rust with GPUI (Zed's UI framework).
Everything not listed under v1 is deferred (see §6). Decisions below were agreed during a
requirements interview; open technical risks are in §7.

## 1. Product

- Read-only, local document reader. No library database, no editing, no sync, no accounts.
- Rust + GPUI. One main window with multiple open documents as tabs (reorder/close); a TOC
  sidebar for the active tab.
- Linux-first; app logic stays cross-platform-friendly (no Linux-only hacks unless required).
- UI language: English.
- App/binary name: `ebla`. License: GPL-2.0-only for ebla's own work (source and original
  assets); third-party crates keep their own licenses.
- v1 distribution: locally built `cargo build --release` binary and a local native convenience
  `.deb` package (`scripts/package-deb.sh`). Debian source packages, Flatpak, AppImage, signing,
  and APT repositories remain deferred.
- Multiple app instances are allowed (no single-instance lock).
- Window size/position is remembered.

## 2. Formats

- **Markdown**: GitHub Flavored Markdown (tables, task lists, strikethrough, autolinks) plus
  footnotes and raw HTML passthrough. Images resolved relative to the Markdown file.
  Math/LaTeX rendering deferred.
- **EPUB**: reflowable EPUB 2 and EPUB 3, including images and SVG.
- Out of scope: DRM/encrypted EPUBs, fixed-layout/comic EPUBs, audio/video, other formats
  (MOBI, PDF, HTML, plain text).
- Markdown is converted to HTML (Comrak) and rendered through the same pipeline as EPUB.

## 3. Rendering architecture (chosen: Blitz → GPUI)

- HTML/CSS is styled and laid out by **Blitz** (Stylo for the CSS cascade, Taffy for layout,
  Parley for text shaping) and **painted through GPUI**. No webview, no GTK/WebKitGTK, no
  browser engine dependency.
- We own the GPUI bridge: painting (anyrender paint scene → GPUI primitives), hit-testing,
  scrolling, invalidation, and resource loading.
- Bridge form (M7 decision): keep anyrender_vello_cpu rasterization into GPUI's image primitive.
  A per-primitive GPUI mapping was evaluated and rejected for v1; see
  [docs/paint-bridge-spike.md](docs/paint-bridge-spike.md).
- CSS target: whatever Blitz 0.3 supports, accepting its known gaps (partial `display:table`,
  `position:sticky` and `text-overflow` in progress, partial multicol, no `@page` or
  `break-inside`).
- **No JavaScript in v1** and no JS settings toggle. Revisit only if a JS engine integration
  exists.
- Documents load only their own local resources through our own loader (`NetProvider`);
  remote URLs are blocked by default (offline reader). A remote-resource setting is deferred.
- Reader settings override book CSS for: theme background/text colors, base font family,
  font-size scaling, line height, column width. All other book CSS is honored as-is.
- Toolchain: builds require Rust ≥ 1.96; current stable verified in the probe is 1.100.1.
  The repo pins this via `rust-toolchain.toml` (the shell's default rustup is 1.92.0 and must
  be updated or bypassed).
- Blitz crate version: attempt `0.3.0-beta.7` first (it resolves together with GPUI 0.3.0);
  fall back to `0.3.0-beta.6`, which was compile-verified, only if beta.7 fails to build.
- Both `blitz-dom` and `blitz-html` are required (`blitz-dom` alone cannot parse HTML strings).
- Risk policy: if Blitz/GPUI integration hits a hard blocker or the CSS gaps prove
  unacceptable, stop and report options. No silent fallback to webview or native-subset
  rendering.

## 4. UI/UX

- Reading view: continuous vertical scrolling, one measured column, TOC sidebar. No pagination.
- Wheel and trackpad scrolling preserves the direction supplied by GPUI; ebla does not add a
  separate natural/reverse-scroll setting or invert platform input a second time. The reader,
  Contents sidebar, and scrollable settings panels use the same direction.
- TOC: EPUB navigation document/NCX; Markdown headings.
- Progress shown as a percentage.
- Links: in-book anchors/footnote links navigate within the document; `http(s)`/`mailto` open
  in the system browser/mail client; other schemes are ignored.
- Opening: file picker, drag-and-drop, CLI argument. First launch shows a welcome/empty state
  with Open + recent files. On launch, restore all open tabs with their reading positions and
  the active tab.
- Shortcuts: Ctrl+O open, Ctrl+W close tab, Ctrl+Tab switch tab, Space/PgDn scroll.
- Appearance settings: theme light/dark/follow-system (no sepia in v1), font family chosen
  from system-installed families, font size, line height, column width.
- Malformed/unsupported/DRM files show an error instead of crashing.
- **Design system**: a `DESIGN.md` at the repo root in the Google Labs DESIGN.md format
  (YAML design tokens + Markdown rationale), validated with the official linter
  (`npx @google/design.md lint DESIGN.md`), written and linted before UI work. Its tokens
  are implemented in the GPUI UI.
  - Scope: app chrome (window, tabs, TOC sidebar, welcome, settings, dialogs) and the
    reader's default light/dark theme values. A book's own CSS remains the book's (subject
    to the reader overrides above).
  - Visual direction: fresh reading-first identity — calm warm-neutral surfaces, one
    restrained accent for interactive elements, UI sans + serif reading typography, modest
    spacing/radii, short ease-out motion.
  - Fonts: system font stacks only; no bundled font files. UI = platform sans, reading
    default = system serif, preferred families with fallback.
  - Method: the project skill `ebla-design` (Laws of UX, lawsofux.com; project root
    `.agents/skills/ebla-design/`) governs UI/UX decisions and reviews; load it whenever
    changing DESIGN.md or the UI.

## 5. Persistence

- XDG dirs: config in `~/.config/ebla`, state in `~/.local/state/ebla`.
- Persisted: settings, last file, per-file reading positions, open tabs (with active tab).

## 6. Deferred beyond v1

Search in document; bookmarks; annotations/highlights; text selection/copy; pagination;
math rendering; sepia theme; remote-resource setting; distribution packaging beyond the local
convenience `.deb` (source packages, Flatpak, AppImage, signing, APT repositories); EPUB JavaScript;
media playback; editing; fixed-layout EPUB; DRM; other formats.

## 7. Verified technical facts and known risks

- Spike (2026-12-16): `gpui`/`gpui_platform` 0.3.0 and `blitz-dom`/`blitz-html`/`blitz-traits`
  0.3.0-beta.6 compile together (`cargo check` passes, 0 errors, 710 packages). Taffy resolves
  to a single 0.16.1. beta.7 resolves but was not compiled.
- No GPUI paint backend for Blitz exists: we must write the adapter over GPUI's
  `paint_quad` / `paint_path` / `paint_glyph` / `paint_image`, or translate layout boxes
  into GPUI elements. This is the main engineering effort.
- Two text stacks: GPUI's app UI uses cosmic-text 0.19; Blitz's documents use Parley 0.13.
  They compile together but do not share shaping/fonts, so the bridge must translate
  Parley's shaped glyph runs to GPUI glyph painting (or paint document text another way).
- Blitz `DocumentConfig` supports viewport, base URL, and a custom `NetProvider`; layout via
  `doc.resolve(0.0)` and `TreeTraverser`/`node.final_layout()`; painting via
  `blitz_paint::paint_scene` into an anyrender `PaintScene`.
- Stylo (transitive, MPL-2.0) is compatible with the app's GPL-2.0-only license.
- Node 24 / npm 11 are available for the DESIGN.md linter.
