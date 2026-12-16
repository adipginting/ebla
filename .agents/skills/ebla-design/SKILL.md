---
name: ebla-design
description: Apply Laws of UX (lawsofux.com) to ebla's GPUI reader UI. Use when designing or reviewing any ebla screen or component (tabs, TOC sidebar, reading view chrome, settings, welcome, dialogs), when authoring or editing DESIGN.md, or when choosing layout, typography, color, motion, feedback, or microcopy.
---

# ebla design — Laws of UX

ebla is a reading-first local reader (see `REQUIREMENTS.md`) whose visual identity lives in
`DESIGN.md`. This skill is the method for UI/UX decisions and reviews; requirements and
DESIGN.md are binding. The canonical law source is https://lawsofux.com (© Jon Yablonski,
CC BY-NC-ND 4.0): consult the site for a law's full explanation. The notes in `references/`
are our own paraphrases plus ebla checks, not copies.

## Procedure

1. **Name the surface and its job.** Say which surface you are changing (reading view, tab
   strip, TOC sidebar, welcome/recent, settings, dialog, error/empty state) and the one job
   it must do. In ebla the user's attention normally belongs to the document, not the chrome.
   Done when the surface and its job are stated in one sentence.
2. **Walk the surface's laws.** Open `references/surface-checklists.md`, find the surface,
   and apply every law it names using `references/law-checks.md`. For a new screen, a
   redesign, or any DESIGN.md change, account for all 30 laws — apply each or dismiss it
   with one line. Done when no named law is left unexamined.
3. **Resolve tensions out loud.** When two laws, or a law and a requirement, pull apart,
   prefer the user's reading task over aesthetics, requirements over heuristics, and the
   existing design system over a new one. Dark patterns (exploiting Cognitive Bias,
   weaponizing Zeigarnik, fake urgency) are out. If the trade-off is material, ask the user
   before choosing.
4. **Put the decision in DESIGN.md.** Token or component changes go into DESIGN.md (YAML
   tokens + rationale), not as ad-hoc values in code; implement from those tokens. Validate
   with `npx @google/design.md lint DESIGN.md`. If a one-off is unavoidable, record why next
   to the component it affects. Done when the lint reports 0 errors and every warning is
   addressed or explained.
5. **Verify the rendered UI.** Check the running interface, not only the code: WCAG AA
   contrast (the linter flags component pairs), keyboard reachability and a visible focus
   state for every control, reduced-motion honored, hit targets matching what is drawn, and
   no content shifting under the reader. If the UI cannot be rendered in the current
   environment, name what remains unverified. Done when each check is either verified or
   explicitly listed as unverified.

## Boundaries

- Requirements win: v1 has no JS, no webview, no bundled fonts, light/dark/follow-system
  themes, and reader overrides limited to theme colors, base font family, font-size scaling,
  line height, and column width (REQUIREMENTS.md §4). Book CSS is honored otherwise.
- Accessibility baseline: contrast, keyboard access, visible focus, reduced motion, and
  color-independent state cues are required, not optional polish.
- Motion serves state change only (short ease-out) and must never delay content or input.
- Only ebla's own chrome and default reader tokens are in scope; a book's CSS is the book's.
