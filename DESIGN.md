---
version: alpha
name: ebla
description: A calm, reading-first desktop reader for local Markdown and EPUB books.
---

## Overview

ebla is a local reader whose interface recedes behind the text. The identity is warm and
quiet: paper-toned neutrals, a single clay accent reserved for action, selection, and the
app mark, system UI type for chrome, and a serif reading face. Surfaces are flat; grouping
comes from tonal layers, spacing, and a thin outline, not from shadows. Motion is short and
only explains a state change. Light and dark are equal citizens: light is the screen version
of warm paper, dark is ink on a dim desk.

The reader's attention belongs to the book: chrome is furniture, one action leads each
surface, and nothing moves while the reader is reading.

The app mark is a flat-vector reading mark on the deep clay field: a cuneiform-style hash
heading (built from angular wedge strokes) beside three document lines, a full-width rule, a
document line interrupted by a Markdown dropdown caret (∨), and a checklist with wedge
bullets. It is the whole mark; there are no decorative scenes. The mark is a fixed image,
not a theme component; it appears as the app icon, at the start of the top bar, and above
the welcome message. It is small, static, non-interactive, and never appears in the reading
column. Its clay field is `colors.primary` and its incisions are
`colors.light.on-primary-container`. No new hues are introduced.

## Colors

The palette is built from warm paper neutrals with one restrained clay accent
(`colors.primary`, `colors.on-primary`). Each theme has its own surface, ink, and
accent-container tokens so both can meet contrast targets without relying on the other.

- **Light:** `colors.light.surface` is the reading paper; `colors.light.surface-container`
  is chrome and grouped controls; `colors.light.on-surface` is body ink;
  `colors.light.on-surface-variant` is secondary text; `colors.light.outline` is the
  divider hairline. `colors.light.primary-container` / `colors.light.on-primary-container`
  are hover and selected-action states.
- **Dark:** the same roles inverted for a dim room; the accent (`colors.dark.primary`)
  lightens so it remains legible on `colors.dark.surface`.
- **Error:** banners use the `light.error-container` / `light.on-error-container` and
  `dark.error-container` / `dark.on-error-container` pairs; error text uses
  `error` / `dark.error`.
- **Rule:** the accent marks the one primary action, the active tab, the selected contents
  row, and the app mark. Nothing else carries the accent.

```yaml
colors:
  primary: "#8A4E31"
  on-primary: "#FFFFFF"
  error: "#B3261E"
  on-error: "#FFFFFF"
  light:
    surface: "#FAF7F0"
    surface-container: "#F1ECDF"
    on-surface: "#2B2822"
    on-surface-variant: "#6A6458"
    outline: "#CBC3B4"
    primary-container: "#F4DCCF"
    on-primary-container: "#3C1D0F"
    error-container: "#FDE7E4"
    on-error-container: "#5C1310"
  dark:
    surface: "#16140F"
    surface-container: "#211E18"
    on-surface: "#EAE4D7"
    on-surface-variant: "#BDB5A5"
    outline: "#3B352C"
    primary: "#E9B49A"
    on-primary: "#4A2415"
    primary-container: "#6B3A22"
    on-primary-container: "#F7DCCF"
    error: "#F2B8B5"
    on-error: "#601410"
    error-container: "#8C1D18"
    on-error-container: "#FCE4E1"
```

## Typography

Chrome uses the platform's sans; reading uses a serif stack; code and raw HTML snippets use
a monospace stack. No fonts are bundled: every family is a preference with a generic
fallback. Sizes are the reader's defaults and can be overridden in Appearance.

```yaml
typography:
  ui-title:
    fontFamily: "Inter, Cantarell, Noto Sans, system-ui, sans-serif"
    fontSize: 20px
    fontWeight: 600
    lineHeight: 1.3
  ui-body:
    fontFamily: "Inter, Cantarell, Noto Sans, system-ui, sans-serif"
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.45
  ui-body-strong:
    fontFamily: "Inter, Cantarell, Noto Sans, system-ui, sans-serif"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 1.45
  ui-label:
    fontFamily: "Inter, Cantarell, Noto Sans, system-ui, sans-serif"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 1.3
  reader-body:
    fontFamily: "Literata, Noto Serif, Georgia, serif"
    fontSize: 18px
    fontWeight: 400
    lineHeight: 1.6
  reader-heading:
    fontFamily: "Literata, Noto Serif, Georgia, serif"
    fontSize: 28px
    fontWeight: 600
    lineHeight: 1.25
  reader-caption:
    fontFamily: "Literata, Noto Serif, Georgia, serif"
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.4
  mono:
    fontFamily: "JetBrains Mono, DejaVu Sans Mono, monospace"
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.5
```

## Layout

A 4 px base spacing scale supports the chrome; the reading column is independently measured
and centered inside the reading surface. The Contents sidebar defaults to 280 px and can be
widened to 480 px; the tab strip is 40 px tall, and the reading column is 720 px by default.
Where the window has room, the sidebar leaves at least 360 px for the reading area; the 280 px
minimum wins on narrower windows. Its visibility and width are remembered as layout
preferences, and the top-bar Markdown mark sits in a 32 px slot around 24 px of artwork.
Readable line length wins over edge-to-edge text; Appearance adjusts sidebar width, column
width, line height, and type size without touching the rest of the chrome.

```yaml
spacing:
  none: 0px
  xs: 4px
  sm: 8px
  md: 12px
  lg: 16px
  xl: 24px
  2xl: 32px
  3xl: 48px
  sidebar-width: 280px
  sidebar-width-min: 280px
  sidebar-width-max: 480px
  sidebar-reading-min: 360px
  sidebar-resize-handle: 8px
  focus-ring: 2px
  tab-height: 40px
  reading-column: 720px
```

## Elevation & Depth

Flat by default. Depth is tonal: `surface-container` panels sit on `surface`. A single-pixel
`outline` separates regions that would otherwise float; there are no drop shadows in the
app chrome. Focus rings are the one outline-shaped exception: a 2 px spread-only ring in the
on-surface color, with no blur or offset. The dimmed scrim of a modal is the other exception.

## Shapes

Corners are modest: 4 px for compact controls, 8 px for buttons and tabs, 12 px for panels
and menus, 16 px for dialogs. Nothing is pill-shaped except small status chips, if any.

```yaml
rounded:
  none: 0px
  sm: 4px
  md: 8px
  lg: 12px
  xl: 16px
  full: 9999px
```

## Motion & Micro-interaction

Motion is quick and understated. State changes use 120 ms ease-out; surfaces that appear use
a 200 ms decelerate curve; exits are shorter. Motion only communicates a change that already
happened — content is never animated while reading, and scrolling is immediate. Honor
reduced-motion. Hiding the sidebar is immediate. Resizing previews with a neutral guide and
commits when the pointer is released, so content is not animated through intermediate
reflows. Wheel and trackpad direction follows the platform event in the reader and scrollable
panels; ebla does not apply a second inversion or introduce a separate direction setting.

```yaml
motion:
  state-change:
    duration: 120ms
    delay: 0ms
    timingFunction: ease-out
  surface-enter:
    duration: 200ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
  surface-exit:
    duration: 150ms
    delay: 0ms
    timingFunction: ease-in
```

## Voice & Content Strategy

- **Tone:** quiet, plain, and helpful. Say what happened and what to do next; no exclamation
  marks, no marketing language, no blame.
- **Capitalization:** sentence case for headings, buttons, labels, and menus.
- **Terminology:** "book" for an opened document, "tab" for the open-book strip, "Contents"
  for the table of contents, "Appearance" for reading settings, "Open book" for the file
  action. Don't call books "files" in UI copy once they're open.
- **Button labels:** verb phrases that name the outcome — "Open book", "Close tab", "Choose
  file", "Reset appearance". Never "OK" or "Submit".
- **Empty and error states:** an empty library says "Open a book to start reading" and
  offers the open action. An error names the book and the problem, then offers a next step:
  "Couldn't open X. It may be damaged or use an unsupported format."
- **Numbers:** show reading progress as a whole percentage; use the reader's locale decimal
  and grouping conventions where relevant.

## Components

Component tokens encode the recurring chrome pieces. Variants are separate entries; light
and dark use corresponding names. Component geometry comes from the spacing and rounded
tokens; the reading surface is not a component — it is the book.
Secondary actions sit on the container surface with a one-pixel outline, so they stay
distinct when they appear inside a tonal panel.
Every interactive chrome control has a focus target. Tab and Shift+Tab move between
controls, Enter or Space activates, Up and Down move within Contents and the font list, and
Left and Right adjust numeric controls. Escape closes panels or leaves chrome focus.
Selection, hover, and focus remain separate states.
Tabs reorder by dragging; the drag preview uses the tab's title, surface, and outline, keeps
the active tab active, and adds no permanent drag handle. Reordering on drop is immediate.
Layout is incremental. While a refreshed layout's prefix is being prepared, show "Preparing
book…" in the reading area; once a prefix is ready, keep it visible while the remaining chapters
load. Replace the reading percentage in the top bar and Contents footer with "Loading…" until
all chapter heights are known. Loading is static text; no spinner or animation is used.

```yaml
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-primary}"
    typography: "{typography.ui-body-strong}"
    rounded: "{rounded.md}"
    padding: 8px
    height: 36px
  button-primary-hover:
    backgroundColor: "{colors.light.primary-container}"
    textColor: "{colors.light.on-primary-container}"
  button-primary-dark:
    backgroundColor: "{colors.dark.primary}"
    textColor: "{colors.dark.on-primary}"
    typography: "{typography.ui-body-strong}"
    rounded: "{rounded.md}"
    padding: 8px
    height: 36px
  button-primary-hover-dark:
    backgroundColor: "{colors.dark.primary-container}"
    textColor: "{colors.dark.on-primary-container}"
  button-secondary:
    backgroundColor: "{colors.light.surface-container}"
    textColor: "{colors.light.on-surface}"
    typography: "{typography.ui-body}"
    rounded: "{rounded.md}"
    padding: 8px
    height: 36px
  button-secondary-dark:
    backgroundColor: "{colors.dark.surface-container}"
    textColor: "{colors.dark.on-surface}"
    typography: "{typography.ui-body}"
    rounded: "{rounded.md}"
    padding: 8px
    height: 36px
  tab-active-light:
    backgroundColor: "{colors.light.surface-container}"
    textColor: "{colors.light.on-surface}"
    typography: "{typography.ui-body}"
    rounded: "{rounded.sm}"
  tab-active-dark:
    backgroundColor: "{colors.dark.surface-container}"
    textColor: "{colors.dark.on-surface}"
    typography: "{typography.ui-body}"
    rounded: "{rounded.sm}"
  sidebar-light:
    backgroundColor: "{colors.light.surface-container}"
    textColor: "{colors.light.on-surface}"
    typography: "{typography.ui-body}"
  sidebar-dark:
    backgroundColor: "{colors.dark.surface-container}"
    textColor: "{colors.dark.on-surface}"
    typography: "{typography.ui-body}"
  reader-surface-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.on-surface}"
    typography: "{typography.reader-body}"
  reader-surface-dark:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.on-surface}"
    typography: "{typography.reader-body}"
  text-muted-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.on-surface-variant}"
    typography: "{typography.ui-label}"
  text-muted-dark:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.on-surface-variant}"
    typography: "{typography.ui-label}"
  divider-light:
    backgroundColor: "{colors.light.outline}"
    height: 1px
  divider-dark:
    backgroundColor: "{colors.dark.outline}"
    height: 1px
  error-banner-light:
    backgroundColor: "{colors.light.error-container}"
    textColor: "{colors.light.on-error-container}"
    typography: "{typography.ui-body}"
    rounded: "{rounded.md}"
    padding: 12px
  error-banner-dark:
    backgroundColor: "{colors.dark.error-container}"
    textColor: "{colors.dark.on-error-container}"
    typography: "{typography.ui-body}"
    rounded: "{rounded.md}"
    padding: 12px
  error-action-light:
    backgroundColor: "{colors.error}"
    textColor: "{colors.on-error}"
    typography: "{typography.ui-body-strong}"
    rounded: "{rounded.md}"
  error-action-dark:
    backgroundColor: "{colors.dark.error}"
    textColor: "{colors.dark.on-error}"
    typography: "{typography.ui-body-strong}"
    rounded: "{rounded.md}"
```

## Do's and Don'ts

- Do keep the reading column the quietest thing on screen; chrome is furniture.
- Do reserve the clay accent for the primary action, active tab, selected contents row, and
  app mark.
- Do use the ebla Markdown mark only as the app identity: app icon, top bar, and welcome; keep
  it small, static, and outside the reading column.
- Do use tonal surfaces and the hairline outline for grouping instead of shadows.
- Do pair every accent or state with a non-color cue (weight, label, icon, position).
- Do show the focus ring on the keyboard-focused chrome control; pair it with the control's
  label or action text rather than relying on color alone.
- Do keep the reading position stable when the sidebar is hidden, shown, or resized.
- Do keep a built prefix readable while remaining chapters load, and use static status text
  until the reading percentage is meaningful.
- Do label the sidebar controls by outcome: Hide while it is open, Show contents while it is
  closed.
- Don't add controls, badges, or animation while the reader is reading.
- Don't reflow the reading surface continuously while the sidebar width is being dragged.
- Don't add other pictures, cuneiform textures, or decorative imagery to the reading surface
  or chrome.
- Don't add extra script or symbols to the app mark; the hash heading, document lines, caret,
  and checklist are the whole mark.
- Don't make the book's own CSS follow ebla's design system; ebla's tokens style the chrome
  and the reader defaults only.
- Don't invent new hues for one screen; extend the tokens instead and re-run the DESIGN.md
  linter.
