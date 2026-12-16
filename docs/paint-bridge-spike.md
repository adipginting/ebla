# Paint bridge spike: anyrender → GPUI primitives

Status: **no-go for v1**. The reader keeps the CPU-raster image bridge.

Evaluated against GPUI 0.3.0, anyrender 0.16.0, and Blitz 0.3.0-beta.7.

## Question

Blitz paints into an `anyrender` `PaintScene`. Today `ebla` renders that scene with
`anyrender_vello_cpu` and paints the resulting bitmap through GPUI's image primitive. Keeping
the same layout and hit-testing, could we map the scene's primitives directly onto GPUI's
painting API instead?

## What was measured

`render::tests::paint_scene_inventory_probe` records the scene Blitz emits for four samples.
Each sample is one viewport at 480 × 320 CSS pixels, scale 1.0. The test is
`#[ignore]`-marked and prints its counts; rerun it with:

```sh
./scripts/cargo.sh test --lib render::tests::paint_scene_inventory_probe -- --ignored --nocapture
```

The samples are:

- a chapter from `tests/fixtures/sample.md` (Markdown);
- a chapter from `tests/fixtures/mini.epub`;
- a synthetic page using common book/HTML CSS: a two-stop linear gradient, border radius, a box
  shadow, rounded `overflow: hidden`, and underlined text;
- a synthetic page adding `clip-path`, `filter`, and `mask-image`.

| Scene | Fill | Stroke | Glyph runs | Glyphs | Layers | Clip layers | Mask layers | Shadows | Gradient fills | Filtered layers | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `sample.md` chapter | 2 | 1 | 17 | 112 | 0 | 0 | 0 | 0 | 0 | 0 | 20 |
| `mini.epub` chapter | 6 | 1 | 6 | 24 | 4 | 4 | 0 | 0 | 0 | 0 | 29 |
| CSS-common page | 4 | 1 | 4 | 69 | 0 | 2 | 0 | 1 | 1 | 0 | 14 |
| CSS-rich page | 7 | 0 | 5 | 39 | 3 | 2 | 1 | 1 | 2 | 1 | 25 |

Counts are individual `PaintScene` commands, not unique elements. "Total" also includes
`PopLayer` commands and any commands not shown in the named columns. Gradient fills are a subset
of Fill, and filtered layers are a subset of Layers. These viewports did not happen to emit an
image/pattern brush command; image and SVG content would add those as well.

The text-only Markdown sample already needs 17 glyph runs and 112 positioned glyphs. A plain
EPUB chapter emits layers and clip layers. The synthetic samples show that ordinary styling
features (gradients, shadows, rounded clips, text decoration) already produce commands whose
GPUI equivalents are incomplete or missing.

## Mapping check against GPUI 0.3.0

The public `Window` painting surface was checked against the `PaintScene` command set:

| anyrender command | GPUI 0.3.0 surface | Gap |
| --- | --- | --- |
| `Fill` | `paint_path`, `paint_quad` | A GPUI path fill takes a `Background`, which is a solid color or a single two-stop linear gradient. anyrender supports arbitrary stop counts, radial/conic gradients, image/pattern brushes, and per-brush transforms. |
| `Stroke` | none | There is no GPUI stroke primitive. Blitz uses strokes for borders and text decoration. Outlining with CPU path expansion would duplicate part of a paint backend and would not preserve every dash/join/cap and anti-aliasing setting. |
| `GlyphRun` | `paint_glyph` | GPUI paints a glyph through a `FontId` from its own `TextSystem`; anyrender supplies Peniko `FontData` (font bytes and face index) and positioned glyph IDs. There is no direct mapping. GPUI's glyph paint also takes only a solid color, with no normalized variation coordinates, emboldening, glyph transforms, glyph strokes, brush transforms, or per-run anti-aliasing. |
| `PushLayer` (clip, alpha, blend, filter, backdrop filter, transform) | `paint_layer`, `with_content_mask` | A GPUI content mask is a rectangle (`Bounds`). There is no path clipping, blend mode, filter, or backdrop-filter layer. |
| `PushClipLayer` | rectangular content mask only | Arbitrary path clips are not representable. |
| `PushMaskLayer` | none | GPUI has no mask-layer primitive. |
| `BoxShadow` | `paint_drop_shadows`, `paint_inset_shadows` | Rounded rectangles are supported, but anyrender's `BoxShadowCommand` carries a `NonUniformRoundedRect` plus spread and standard deviation with its own blur semantics. Mapping would be partial. |
| Image/pattern brushes | `paint_image`, `paint_svg` | `paint_image` takes axis-aligned bounds, cropping, and corner radii; there is no arbitrary image transform, tiling pattern, or image used as an arbitrary shape brush. `paint_svg` paints an SVG asset, not a general scene image opacity/transform layer. |
| `PopLayer` | layer stack | Only useful once the clipped/filtered layer semantics above are representable. |

The crucial blocker is text. A direct bridge cannot use GPUI's text shaping instead, because
Blitz/Parley already determined the line breaks, fallback fonts, glyph IDs, and positions. The
bridge would have to keep those glyph runs and resolve them against GPUI's font and glyph caches.
Adding book fonts to both systems and matching faces might cover simple static fonts, but it
would duplicate font resolution and cannot express the glyph-run fields listed above.

A bridge that mapped only the easy primitives and rasterized the rest would need to interleave
GPUI vector paints with CPU-rasterized layers at the correct z-order. That is a compositor on top
of the existing rasterizer, not a replacement for it. It would keep the dependency on the CPU
path and add a second implementation of Blitz's clipping, opacity, masking, and painting order.

## Performance

The spike did not lead to a performance comparison. A bridge cannot faithfully represent the
scene under GPUI 0.3.0's public APIs, so a benchmark would compare a faithful CPU rendering with
an incomplete one. The current bridge rasterizes only visible slice images and caches them.
Whether a future GPU scene bridge would be faster for ebla's typical pages remains unmeasured.

## Decision

No-go for v1. Keep `anyrender_vello_cpu` and GPUI's image primitive:

- it honors Blitz's full scene, including text, embedded fonts, images, SVG, transforms, masks,
  filters, shadows, and layers;
- it does not duplicate a paint backend that is still moving during Blitz's beta;
- it has no unresolved font-identity or variable-font mapping, and GPU text quality does not
  have to be reconciled with Parley's layout output.

The paint primitives could be revisited if any of these become true:

- GPUI exposes path clipping, masks, blend modes, filters, general brushes, and arbitrary
  transforms for image painting;
- GPUI exposes a direct way to paint external glyph runs against font data, including variable
  coordinates and glyph transforms/strokes;
- Blitz ships a maintained GPUI backend that takes over the scene mapping; or
- a measured performance requirement makes the cost of a hybrid compositor worth it, alongside
  a concrete plan for text and unsupported layers.

A subset bridge on its own is not recommended: basic book pages depend on text, and ordinary
CSS already exercises strokes, rounded clips, gradients, and shadows.

## Artifacts

- `src/render.rs`: ignored `paint_scene_inventory_probe` diagnostic test.
- This decision record.
