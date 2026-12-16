# Surface checklists

Pair these with `law-checks.md`. Each list is the minimum set for that surface: apply every
named law, then add any other law that turns out to bear on the decision. A brand-new screen,
a redesign, or a DESIGN.md change accounts for all 30 laws (apply or dismiss with one line).

## Reading view (document area and its chrome)

- **Flow** / **Selective Attention**: nothing covers, shifts, or animates the reading column; chrome stays quiet while reading.
- **Doherty Threshold**: scrolling, tab switching, and theme/font/column changes are visible immediately; longer work shows progress and never blocks input.
- **Peak-End Rule**: returning to a tab or the app restores the exact position.
- **Cognitive Load**: progress is a single quiet signal; no modal over the text.
- **Tesler's Law**: EPUB/CSS/file quirks are absorbed by the renderer, not surfaced as choices.
- **Reader overrides (REQUIREMENTS.md §4)**: theme colors, base font family, font-size scaling, line height, column width; all other book CSS honored.

## Tab strip

- **Fitts's Law**: tabs and close buttons are comfortable targets; close is visible without inviting misclicks.
- **Von Restorff Effect**: the active tab is unmistakable; only one is.
- **Hick's Law** / **Choice Overload**: the strip stays scannable; no extra controls competing with book tabs.
- **Serial Position Effect**: important actions at the ends, not buried mid-strip or mid-menu.
- **Jakob's Law**: Ctrl+W, Ctrl+Tab, and reorder/close follow desktop reader conventions.

## TOC sidebar

- **Law of Proximity** / **Law of Similarity**: indentation and spacing carry hierarchy; the current entry is distinct.
- **Miller's Law** / **Chunking**: long TOCs stay scannable; respect the source's grouping; no decoration.
- **Fitts's Law**: rows are tall enough targets; expand/collapse hit area is separate and predictable.
- **Goal-Gradient Effect**: current position marked and kept up to date while reading.
- **Selective Attention**: the sidebar stays quiet; no animation unless it is being opened or closed.

## Settings

- **Hick's Law** / **Choice Overload**: group settings; default-first; rarely used controls are not in v1.
- **Law of Common Region** / **Law of Proximity**: related controls share a bounded group; labels sit with their controls.
- **Working Memory**: values visible while adjusting; no recall required.
- **Doherty Threshold**: appearance changes preview immediately without losing scroll position.
- **Tesler's Law** / **Occam's Razor**: no CSS jargon; reader overrides only the five agreed properties.
- **Jakob's Law**: standard control shapes and keyboard access.

## Welcome / recent files

- **Paradox of the Active User**: Open is the obvious first action; no tutorial gate.
- **Fitts's Law** / **Choice Overload**: recents are bounded and clearly secondary to Open.
- **Serial Position Effect** / **Goal-Gradient Effect**: the resume/continue entry is where the eye lands; progress shown plainly.
- **Peak-End Rule**: empty state still leaves confidence — name accepted formats (Markdown, reflowable EPUB) and how to open.
- **Postel's Law**: unsupported or malformed files lead to a clear message, not a dead end.

## Dialogs, errors, empty states

- **Peak-End Rule**: errors never lose reading position; the recovery action is obvious.
- **Postel's Law**: name the file and the problem; accept what can be accepted.
- **Selective Attention**: one message, one action; no modal unless it blocks.
- **Cognitive Bias**: no dark patterns, no misleading defaults.
- **Jakob's Law**: predictable placement and button order.

## Motion

- **Flow** / **Doherty Threshold**: short ease-out; never delays content or blocks input.
- **Aesthetic-Usability Effect**: motion only clarifies a state change.
- **Accessibility boundary**: reduced-motion is honored; no motion is essential to understanding state.
