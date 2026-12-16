# ebla assets

## Application icon

`ebla.svg` and the `ebla-*.png` files are the ebla application icon: an original vector
depiction of the famous Ebla tablet from Ebla (Tell Mardikh), Syria. It shows a pale clay
tablet bearing the cuneiform name of Ebla, 𒌈𒆷 (eb₂-la), on a deep clay field. The two signs
are arranged vertically so they remain large and legible at icon sizes. The name is the whole
inscription. No photographic pixels are used.

The design uses the existing DESIGN.md palette, not new hues:

| Part | Token | Value |
| --- | --- | --- |
| Field | `colors.primary` | `#8A4E31` |
| Tablet | `colors.light.primary-container` | `#F4DCCF` |
| Tablet edge | `colors.dark.primary-container` | `#6B3A22` |
| Incisions and tonal shadow | `colors.light.on-primary-container` | `#3C1D0F` |

The icon is fixed across light and dark themes; it is an image asset, not a theme component.

Files:

- `ebla.svg` — vector source (self-contained paths; no font is needed to open it).
- `ebla-32.png`, `ebla-48.png`, `ebla-64.png`, `ebla-128.png`, `ebla-256.png`, `ebla-512.png` —
  raster exports for the window icon, in-app mark, and Debian package.
- `ebla.desktop` — desktop entry template used by `scripts/install-user.sh` and the Debian
  package. `Icon=ebla` expects the icon to be installed in the hicolor theme under the name
  `ebla`.
- `OFL-1.1.txt` — license for the cuneiform glyph outlines (see below).

The application embeds `ebla-512.png` for the X11 window icon and `ebla-256.png` for the
in-app top-bar and welcome marks. On Wayland, the launcher/taskbar icon comes from the desktop
entry and the icon theme; `scripts/install-user.sh` installs those for the current user, and
`scripts/package-deb.sh` installs the same files under `/usr`.

## Cuneiform outlines

The cuneiform glyphs in `ebla.svg` were generated from **Noto Sans Cuneiform** (copyright
2010–2020 Google Inc. / Google LLC), licensed under the SIL Open Font License, Version 1.1
(`OFL-1.1.txt`). The glyphs are converted to paths in the SVG; the font is not required at
runtime. The rest of the icon's shapes and composition are original to ebla.

## Visual reference

The composition is informed by the well-known Ebla tablet cast in the Museo d'Arte
Orientale, Rome — photographed by Davide Mauro and available under CC BY-SA 4.0 on
[Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Calco_di_tavoletta_in_terracotta_da_Ebla_-_Museo_d%27Arte_Orientale_Roma.jpg)
— and the wider Ebla tablets category. The icon is a new, simplified drawing, not a
reproduction of that photograph.
