# ebla

ebla is a calm, local, reading-first desktop reader for Markdown and reflowable EPUB books. It
is written in Rust and uses GPUI, Zed's UI framework. Book content is styled and laid out with
Blitz (Stylo CSS cascade, Taffy layout, Parley text) and drawn through GPUI — no webview, no
browser engine, and no JavaScript.

- **v1 scope:** [REQUIREMENTS.md](REQUIREMENTS.md)
- **Visual identity:** [DESIGN.md](DESIGN.md), written in the Google Labs DESIGN.md format
- **App icon:** the Ebla tablet; sources, palette mapping, and licensing in
  [assets/README.md](assets/README.md)
- **UI/UX method:** the project skill in [`.agents/skills/ebla-design`](.agents/skills/ebla-design/SKILL.md)

## What v1 does

- **Formats:** GFM Markdown (tables, task lists, strikethrough, autolinks, footnotes, raw HTML)
  and reflowable EPUB 2/3, including images and SVG.
- **Interactive task lists:** clicking a task-list checkbox in a Markdown document toggles it
  and rewrites the corresponding `- [ ]` / `- [x]` in the source file atomically (the one
  edit exception to read-only v1). EPUB books stay read-only. Checkboxes are centered against
  their line in the reader stylesheet.
- **Natural scroll everywhere:** wheel scrolling always follows the natural-scrolling
  convention in every ebla surface — the reader column, the Contents sidebar, the Appearance
  panel, and the font list: rolling the wheel away from you (up) moves the page up to reveal
  content lower down, and pulling it toward you (down) moves the page down. There is no scroll
  setting; the behavior is enforced uniformly. The Contents sidebar chains to the reader when
  the TOC is at its end, and the TOC follows the current section as the reader moves.
- **Back / Forward:** Alt+Left / Alt+Right (or the top-bar Back/Forward buttons) walk the
  navigation trail: TOC jumps, in-book links, opening a document and switching tabs are all
  recorded as stops with their reading positions. Forward entries are dropped when a new
  navigation starts, and Forward re-visits a stop. Closed tabs are reopened from the trail.
- **Remembered last document:** the trail and the last opened document (with reading position)
  are saved to the `~/.ebla` dot file. On launch with no session state or CLI paths, ebla
  reopens the last document at its saved position.
- **Search in document:** Ctrl+F (or the top-bar Find button) opens a find bar with an input
  field, match counter, previous/next and close. Matching is case-insensitive over the rendered
  text of every chapter (Markdown and EPUB), every match is highlighted over the reader, and
  Enter / Shift+Enter step through matches, wrapping around and scrolling to each hit. Escape
  closes the find bar.
- **Reading:** continuous vertical scrolling in a measured column; one window with a tab strip
  that reorders by drag; a TOC sidebar that can be hidden or widened; percentage progress.
- **Opening:** file picker, drag-and-drop, and CLI paths; a welcome screen with recent files;
  restore all tabs and each file's position on launch; remember window size/position.
- **Multiple instances:** each instance keeps its own session and window geometry while
  settings, recent files, and reading positions merge instead of replacing another instance's
  data.
- **Appearance:** light/dark/follow-system, reading font family from system fonts, font size,
  line height, and column width. Reader settings override the book for those properties,
  including absolute font sizes; the rest of the book's CSS is honored.
- **Shortcuts:** Ctrl+O open, Ctrl+W close tab, Ctrl+F find, Alt+Left / Alt+Right back/forward,
  Ctrl+Tab / Ctrl+Shift+Tab switch tabs, Ctrl+Shift+PageUp/PageDown move the active tab,
  Ctrl+B hide/show the Contents sidebar, Space/PageDown and PageUp scroll, Home/End jump to
  top/bottom, Escape closes the find bar, Appearance, or errors.
- **Keyboard focus:** Tab / Shift+Tab move through chrome controls, Enter or Space activates,
  Up/Down moves within Contents and the font list, and Left/Right adjusts numeric controls.
  Escape closes Appearance/errors, or leaves chrome focus when no panel is open.
- **Sidebar:** hide or show Contents, widen it from 280 to 480 px, and remember the width and
  visibility in settings. Reading position is preserved when the sidebar appears, disappears, or
  changes width.
- **Confinement:** resources load only from the opened book (or the Markdown file's directory);
  remote URLs and arbitrary local files are refused. No JavaScript runs.
- **Errors:** malformed, unsupported, or DRM-protected files produce a readable error instead
  of a crash.
- **Identity:** an original Ebla tablet mark — a pale clay tablet bearing the cuneiform name of
  Ebla on the clay field — used as the app icon, the X11 window icon, the top-bar mark, and the
  welcome mark.
- **Packaging:** a readable local `.deb` flow installs the binary, desktop launcher, icons, and
  license notices system-wide. It is a native-architecture convenience package, not a signed
  distribution artifact.

### Narrow editing exception and natural scroll (v1.1)

Read-only remains the rule; the exceptions are explicit and narrow:

- **Task-list toggling** rewrites only the checkbox state character (`[ ]` ↔ `[x]`, upper-case
  `[X]` preserved as checked and rewritten to `[x]`/`[ ]` on toggle) in a Markdown file via an
  atomic temp-file rename. The checkbox DOM is hit-tested through Blitz; the source line is
  located by scanning list markers in document order (fenced code, thematic breaks, and
  blockquotes are handled). A failed write reverts the view and shows the error banner. Only
  Markdown is toggled; EPUB is read-only.
- **Natural scroll is enforced everywhere** and has no setting: the pointer wheel delta is
  always inverted, in the reader (via `on_scroll`) and in every GPUI `overflow_scroll`
  container — the Contents sidebar, the Appearance panel and the font list — via capture-phase
  wheel interceptors. Keyboard scrolling (PageUp/PageDown, Home/End, Space) keeps its normal
  top-down meaning, and the document content order is unchanged (top-down). Older settings
  files that still contain `natural_scroll`/`reverse_scroll` load without error and the keys
  are dropped on the next save.
- **Search in document** (v1.1) matches the query case-insensitively against each chapter's
  Blitz inline text layout (in `render.rs`), converts the Parley selection geometry into
  document coordinates, and returns hits in reading order across chapters (`reader.rs`,
  `ReaderLayout::search`). The App keeps one find-bar state; matches are recomputed when the
  query changes or the active layout changes, and are shown as highlight rects over the reader
  with the current hit emphasized. It covers Markdown and EPUB alike; text selection and
  copy remain out of scope.

Out of scope for v1 (per REQUIREMENTS.md): DRM, fixed-layout/comic EPUBs, audio/video, other
formats, bookmarks, annotations, selection/copy, pagination, math rendering, sepia,
Flatpak/AppImage, Debian source packages and signed APT repositories, EPUB JavaScript, editing.

## Build and run

Prerequisites:

- **Rust 1.100.1** (pinned in `rust-toolchain.toml`; Blitz requires at least 1.96).
- **Linux:** GPUI's usual X11/Wayland development packages, including xkbcommon-x11, xcb, and
  wayland libraries. See <https://gpui.rs/get-started>.

This checkout carries its development toolchain, Cargo home, and target directory under
`.probe/`. The wrapper uses them when present and also works around hosts that ship only the
`libxkbcommon-x11.so.0` runtime library without the linker-facing `.so` name (this machine is one):

```sh
./scripts/cargo.sh build --release
./scripts/cargo.sh run --release -- tests/fixtures/sample.md
./scripts/cargo.sh run --release -- tests/fixtures/mini.epub
```

On a normally configured machine, plain `cargo build --release` works. The wrapper is optional
outside this development directory.

Run it with no arguments for the welcome/recent screen, or pass one or more book paths:

```sh
ebla
ebla path/to/book.epub another.md
```

To install the release binary, desktop entry, and hicolor icons for the current user (so
Wayland launchers and taskbars can show the Ebla tablet icon), run:

```sh
./scripts/install-user.sh
```

It installs to `~/.local/bin/ebla`, `$XDG_DATA_HOME/applications/ebla.desktop`, and
`$XDG_DATA_HOME/icons/hicolor/*/apps/ebla.*`. The installed desktop entry points at the
installed binary directly, so `~/.local/bin` does not need to be on the session PATH. Set
`EBLA_BIN` to install a binary from another location.

### Build a local Debian package

For a system-wide install on Debian or Ubuntu, build a local `.deb`:

```sh
./scripts/package-deb.sh
```

The script builds the release binary through `scripts/cargo.sh`, stages the system layout
from `packaging/deb/` and `assets/`, and writes `dist/ebla_<version>_<arch>.deb`. The version
defaults to the Cargo package version with Debian revision `-1`, the architecture is the
host's `dpkg` architecture, and the maintainer defaults to the checkout's git identity.
Building requires `dpkg-deb` and `dpkg`; no `fakeroot` is needed. Install the result with apt:

```sh
sudo apt install ./dist/ebla_0.1.0-1_amd64.deb
```

The package owns `/usr/bin/ebla`, `/usr/share/applications/ebla.desktop`, the hicolor icons,
and `/usr/share/doc/ebla/{copyright,LICENSE,OFL-1.1.txt}`. It does not
write user configuration or sessions. Its `postinst`/`postrm` scripts refresh the desktop and
icon caches when the relevant tools are installed. The declared runtime dependencies cover the
libraries linked by the binary plus the Wayland, EGL/GLES, and Vulkan libraries GPUI loads at
runtime.

Run `./scripts/package-deb.sh --help` for the options. `--binary PATH` (or `EBLA_BIN`)
repackages an existing binary; `--output-dir` (`DEB_OUTPUT_DIR`), `--version` (`DEB_VERSION`),
and `--maintainer` (`DEB_MAINTAINER`) override the defaults. This is a native-architecture
convenience package, not a Debian source package, signed release, or APT repository.

Configuration lives in `$XDG_CONFIG_HOME/ebla/settings.json` (or `~/.config/ebla/settings.json`);
session state lives in `$XDG_STATE_HOME/ebla/` (or `~/.local/state/ebla/`), with per-instance
sessions under `sessions/`.

## Sessions and multiple instances

Each process gets its own `sessions/<instance>.json` under the state directory. The file holds
that instance's tabs, active tab, and window geometry, and the newest file is restored on the
next launch. The 32 newest session files are kept; older ones are pruned at launch. Writes are
atomic (temporary file plus rename).

The shared `state.json` holds recent files and reading positions. Saves merge with the file on
disk: positions and recent entries are ordered by per-entry update timestamps, so a stale
snapshot cannot overwrite newer data. Settings are merged field by field from the values the
instance actually changed, under an exclusive file lock; two instances changing different
settings both persist, while changing the same field remains last-writer-wins. The merge state
is fixed when an instance starts: changes made by another instance are picked up when the
file is merged on save, not live in a running window.

## Sidebar layout

The Contents sidebar is a global preference. `sidebar_visible` (default `true`) and
`sidebar_width` (default and minimum 280 px, maximum 480 px) live in `settings.json`. The
effective width is also capped so, where the window has room, the reading area keeps at least
360 px; the 280 px minimum wins on narrowly sized windows, and the configured value is retained.

Ctrl+B, the sidebar header's Hide control, and the top bar's Show contents control change
visibility. The right-edge grip and the Appearance Sidebar row change width; dragging previews a
guide and commits on release so the synchronous chapter layout runs once. Reading position is
synced before the reflow and restored from the saved chapter/fraction. Double-clicking the grip
or using Reset sidebar restores 280 px; Reset appearance leaves the sidebar preferences alone.

## Reader text scaling

The Appearance font size sets both the reading root size (relative units scale through CSS) and
a multiplier applied to absolute font sizes in book declarations. The multiplier uses the 18 px
default as its baseline and covers `font-size` plus the `font` shorthand in external
stylesheets requested as `.css` (or data CSS), `<style>` blocks, and inline `style` attributes.
It scales `px` and the other fixed CSS units (`pt`, `pc`, `in`, `cm`, `mm`, `Q`); margins,
widths, and fixed line heights stay as authored. The reader's own injected stylesheet is
excluded. Values mediated through CSS custom properties (`var(--x)`) are not rewritten.

## Rendering implementation

Blitz produces an anyrender `PaintScene`. GPUI 0.3.0 has no anyrender backend, so `ebla` owns the
bridge: the scene is rasterized with `anyrender_vello_cpu` (keeping Parley shaping and Blitz's CSS
paint features) into a BGRA bitmap and drawn through GPUI's `Window::paint_image`. Each chapter is
laid out in a viewport the size of the reading area; the visible viewport-height slices are cached
and painted into a GPUI canvas clipped to the reading viewport.

This is a deliberate trade-off: a CPU-rasterized image drawn through GPUI preserves the full
Blitz/Parlay text and CSS fidelity, at the cost of not mapping every paint primitive directly onto
GPUI's GPU primitives. Hit-testing (Blitz's DOM), scrolling, focus, TOC navigation, and
invalidation are handled by our own code. No browser/webview engine and no GTK/WebKitGTK are used
for rendering. The per-primitive bridge option was evaluated and rejected for v1; see
[docs/paint-bridge-spike.md](docs/paint-bridge-spike.md).

Chapter layout is incremental. A new tab or a change to reading geometry or type builds a prefix
through the active chapter first; the reading area shows "Preparing book…" until that prefix is
ready. Remaining chapters are then appended one at a time, yielding to the foreground loop
between chapters, while the built prefix stays readable. Until every chapter height is known,
the top-bar and Contents-footer reading percentage is replaced by "Loading…"; TOC jumps and
in-book links to chapters that are not laid out yet wait for the target chapter and then apply.

## App icon

The application mark is an original vector drawing of the famous Ebla tablet from Ebla (Tell
Mardikh), Syria: a pale clay tablet bearing the two cuneiform signs of the name Ebla, 𒌈𒆷
(eb₂-la), on the deep clay brand field. The signs are stacked so they stay large and legible at
icon sizes. The source SVG, raster exports, palette mapping using existing DESIGN.md tokens, and
the cuneiform-font notice are in [assets/README.md](assets/README.md).

The app embeds `ebla-512.png` for the X11 window icon and `ebla-256.png` for the top-bar and
welcome marks. On Wayland, launcher/taskbar icons come from the installed desktop entry and
hicolor icon theme; `scripts/install-user.sh` installs those for the current user, while the
`.deb` installs them system-wide. In the top bar the mark sits in a 32 px slot around 24 px of
artwork.

## Tests and validation

```sh
./scripts/cargo.sh test
```

The suite covers Markdown conversion and heading anchors, EPUB parsing/TOC/resource confinement,
chapter layout height and slice rendering, link hit-testing, broken-file errors, reader CSS,
state defaults, DRM detection, icon asset decoding, sidebar hiding/showing, width bounds,
reading-position preservation, and headless GPUI window tests (clicking Appearance, Escape,
keyboard focus traversal/activation, keyboard and wheel scrolling, TOC and font-list navigation,
TOC jumps, Ctrl+W tab close, session restore, theme/font-size rebuilds, window-resize reflow,
tab dragging and tab clicks, sidebar dragging, DRM fixtures, the user installer's layout and
desktop-entry quoting, Debian package metadata and file layout, settings/position/recent merges
across instances, per-instance session restore, absolute font-size scaling in style blocks and
external stylesheets, and EPUB opening in the app shell). Incremental chapter layout is covered
by job-stepping, job replacement, loading-state, and pending-TOC-jump tests.

The ignored paint-bridge diagnostic records Blitz's paint-scene commands and is not part of the
default test run:

```sh
./scripts/cargo.sh test --lib render::tests::paint_scene_inventory_probe -- --ignored --nocapture
```

The ignored visual probe uses GPUI's GPU headless renderer to capture the loading state and a
chrome control focused through the app's focus model (no OS input is synthesized). It writes
`.probe/headless-loading.png`, `.probe/headless-loaded.png`, and `.probe/headless-focus.png`:

```sh
./scripts/cargo.sh test --lib app::tests::headless_screenshot_probe -- --ignored --nocapture
```

Validate the design system with the official linter:

```sh
npm_config_cache=.npm-cache npx -y @google/design.md lint DESIGN.md
```

The current file lints with 0 errors and 0 warnings.

## Project layout

| Path | Purpose |
| --- | --- |
| `src/app.rs` | GPUI application shell, tabs, TOC, settings panel, welcome, actions, persistence glue |
| `src/icon.rs` | Embedded Ebla tablet assets for the X11 window icon and in-app mark |
| `src/book.rs` | Format detection, EPUB parsing via rbook, TOC, Markdown loading, confined resource providers |
| `src/markdown.rs` | Comrak conversion and heading IDs/TOC |
| `src/reader_css.rs` | Reader override stylesheet derived from settings + DESIGN.md theme tokens |
| `src/font_scale.rs` | Absolute font-size preprocessing for book CSS, inline styles, and fetched stylesheets |
| `src/render.rs` | Blitz document per chapter, slice rasterization, fragment/link hit-testing |
| `src/reader.rs` | Continuous-scroll layout across chapters, incremental chapter builder, positions, visible slices |
| `src/state.rs` | Settings/AppState, XDG paths, per-instance sessions, and merge-on-save persistence |
| `src/theme.rs` | DESIGN.md color roles for the GPUI UI |
| `tests/` | Unit/integration tests and fixtures (`sample.md`, `mini.epub`) |
| `assets/` | App icon SVG/PNGs, desktop-entry template, asset notes, and font license |
| `packaging/` | Debian package metadata and maintainer-script templates |
| `scripts/` | Development cargo wrapper, per-user installer, and `.deb` package trigger |
| `docs/` | Decision records, including the paint-bridge spike |
| `.agents/skills/ebla-design/` | Project design skill (Laws of UX) |
| `.probe/` | Development scratch: local toolchain, Cargo cache, probe artifacts (gitignored) |

## Known gaps and notes

- The paint bridge is CPU-raster + a GPUI image primitive. A per-primitive GPUI bridge was
  evaluated and rejected for v1 (see [docs/paint-bridge-spike.md](docs/paint-bridge-spike.md)):
  GPUI 0.3.0 lacks arbitrary path clipping, filters/masks, general brush and image transforms,
  and a direct mapping for Blitz's glyph runs.
- Keyboard focus covers the chrome controls through an internal focus model; OS-level
  screen-reader roles and announcements are not yet exposed.
- Layout is incremental at chapter granularity: a single exceptionally large chapter is still
  parsed and laid out in one foreground step.
- Appearance font scaling rewrites direct `font-size` and `font` declarations; sizes mediated by
  CSS custom properties (`var(--x)`) or fetched stylesheets whose URL is neither a `.css` path nor
  `data:text/css` are not rewritten.
- DRM rejection is based on EPUB markers and encryption metadata: `rights.xml`, Readium LCP's
  `license.lcpl`, FairPlay's `sinf.xml`, content encryption, unrecognized encryption schemes,
  and malformed `encryption.xml` are rejected; the two standard font-obfuscation algorithms are
  allowed.

## License

ebla's own source code and original project assets are licensed under the GNU General Public
License, version 2 only (GPL-2.0-only); see `LICENSE`. This does not cover third-party
libraries used by the project: crates in `Cargo.lock` (GPUI, Blitz, Stylo, Parley, Comrak,
rbook, Vello, and others) keep their own licenses, as listed in each crate's manifest.

The app icon's cuneiform glyph outlines come from Noto Sans Cuneiform under the SIL Open Font
License 1.1; see [assets/README.md](assets/README.md) and `assets/OFL-1.1.txt`.
