# ebla assets

## Application icon

`ebla.svg` and the `ebla-*.png` files are the ebla application icon: a flat vector reading
mark on the deep clay field. It shows a cuneiform-style hash heading (`#`) built from angular
wedge strokes beside three document lines, a full-width rule, a document line interrupted by
a Markdown dropdown caret (`∨`), and a four-row checklist with wedge bullets. The mark is a
square, front-facing, flat 2D drawing: no shading, no shadows, and transparent corners. No
photographic pixels and no font glyphs are used; every outline is original path data.

The design uses the existing DESIGN.md palette, not new hues:

| Part | Token | Value |
| --- | --- | --- |
| Field | `colors.primary` | `#8A4E31` |
| Incisions (hash, lines, caret, bullets) | `colors.light.on-primary-container` | `#3C1D0F` |

The icon is fixed across light and dark themes; it is an image asset, not a theme component.

Files:

- `ebla.svg` — vector source (self-contained paths; no font is needed to open it).
- `ebla-32.png`, `ebla-48.png`, `ebla-64.png`, `ebla-128.png`, `ebla-256.png`, `ebla-512.png` —
  raster exports for the window icon, in-app mark, and Debian package.
- `ebla.desktop` — desktop entry template used by `scripts/install-user.sh` and the Debian
  package. `Icon=ebla` expects the icon to be installed in the hicolor theme under the name
  `ebla`.

The application embeds `ebla-512.png` for the X11 window icon and `ebla-256.png` for the
in-app top-bar and welcome marks. On Wayland, the launcher/taskbar icon comes from the desktop
entry and the icon theme; `scripts/install-user.sh` installs those for the current user, and
`scripts/package-deb.sh` installs the same files under `/usr`.

## Sources

The icon was drawn from a Gemini-generated concept (a cuneiform `#` heading, a Markdown caret
and a checklist) and recreated as clean flat vector geometry snapped to the palette above.
The raster exports were rendered with Inkscape from `ebla.svg`.
