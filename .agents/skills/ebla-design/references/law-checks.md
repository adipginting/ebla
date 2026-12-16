# Laws of UX — ebla checks

All 30 laws as listed at https://lawsofux.com/laws/ (verified 2026-12-16). Paraphrases and
"ebla check" lines are ours; follow the site for each law's full text, origins, and
takeaways. The site's content is CC BY-NC-ND 4.0 — don't copy it into docs or UI copy.

- **Aesthetic-Usability Effect** — Attractive design is perceived as more usable. *ebla:* make the polish clarify state and hierarchy rather than decorate; chrome must never outshine the reading column.
- **Choice Overload** — Too many options overwhelm and stall decisions. *ebla:* one primary action per surface; fold rarely used settings away; the welcome surface shows Open plus a short recent list, not every file.
- **Chunking** — Grouping information in meaningful pieces helps processing. *ebla:* group TOC and settings by meaning; bound the recent list; avoid a single undifferentiated wall of controls.
- **Cognitive Bias** — Judgment systematically deviates from rationality. *ebla:* never exploit it — no fake urgency, guilt, or misleading defaults; defaults are honest and reversible.
- **Cognitive Load** — The mental effort an interface demands. *ebla:* the task is reading; minimize decisions and chrome, keep labels plain, and avoid competing panels or multipane density.
- **Doherty Threshold** — Productive interaction stays under about 400 ms. *ebla:* scroll, theme/font/column changes, and tab switches respond immediately; anything slower shows progress; never block input on layout work.
- **Fitts's Law** — Target acquisition time depends on distance and size. *ebla:* tabs, close buttons, TOC rows, sliders, buttons, and Open/Resume are comfortable targets; drawn area equals hit area; frequent controls sit near the reading context.
- **Flow** — Full immersion in an activity. *ebla:* nothing interrupts reading — no popups, focus stealing, animated scrolling, or layout jumps; opening settings must not lose position.
- **Goal-Gradient Effect** — Effort increases as a goal nears. *ebla:* percent progress and current-chapter marking make finishing tangible; no game-like rewards or streaks.
- **Hick's Law** — Decision time grows with the number and complexity of choices. *ebla:* few controls per surface, one primary action, consistent placement; rarely used knobs stay out of v1.
- **Jakob's Law** — Users expect familiar conventions. *ebla:* tabbed reader, TOC sidebar, settings panel, Ctrl+O/W/Tab, links opening externally, plain file and error terms — match desktop reader conventions.
- **Law of Common Region** — A shared boundary groups items. *ebla:* settings grouped in bounded sections; active tab and TOC have clear regions; the document area is its own region and is not restyled.
- **Law of Proximity** — Nearby objects group together. *ebla:* keep labels next to controls; separate groups with spacing; don't scatter the pieces of one action.
- **Law of Prägnanz** — Ambiguous input is perceived in the simplest form. *ebla:* quiet, simple layouts and unambiguous icons and controls; one meaning per shape.
- **Law of Similarity** — Similar elements are seen as one group. *ebla:* same look means same behavior; interactive, active, and disabled states stay consistent; no lookalike controls doing different things.
- **Law of Uniform Connectedness** — Visually connected elements feel more related. *ebla:* use connection and alignment to express hierarchy (TOC levels, slider plus value); never connect unrelated controls.
- **Mental Model** — How users believe the system works. *ebla:* tab = document, sidebar = the book's TOC, external link = browser; restore resumes at the same place; vocabulary matches desktop files and books.
- **Miller's Law** — Working memory holds about 7 ± 2 items. *ebla:* keep visible option groups small; limit navigation; don't make the reader remember settings or file locations.
- **Occam's Razor** — The explanation with the fewest assumptions wins. *ebla:* remove anything that doesn't help reading; no redundant controls; stay inside the agreed v1 feature set.
- **Paradox of the Active User** — Users start immediately and skip manuals. *ebla:* open straight to Open plus recent files with no tutorial gate; defaults are good enough to start reading now; help appears when needed.
- **Pareto Principle** — Roughly 80% of effects come from 20% of causes. *ebla:* spend design effort on the core loop (open → read → navigate → resume → adjust type); fringe features are deferred.
- **Parkinson's Law** — Work expands to fill the available time. *ebla:* no artificial delays, forced steps, or needless confirmation; never pad a task; reading time belongs to the reader.
- **Peak-End Rule** — Experiences are judged by the peak and the end. *ebla:* fast open and smooth scrolling are the peak; graceful closing with exact position restore is the end; errors keep reading state.
- **Postel's Law** — Be liberal in what you accept, conservative in what you send. *ebla:* parse imperfect EPUB/Markdown tolerantly and render what is valid; errors name the file and the problem; our own DESIGN.md stays strict and linted.
- **Selective Attention** — Attention goes to goal-relevant stimuli. *ebla:* the document is the target; chrome is muted; accent is reserved for active or primary; no badges, spinners, or animation while reading.
- **Serial Position Effect** — First and last items are remembered best. *ebla:* primary actions at the start or end of bars and menus; don't bury Open/Resume or close in the middle.
- **Tesler's Law** — Complexity is conserved; someone must handle it. *ebla:* the renderer absorbs EPUB/CSS/file quirks; settings don't expose implementation choices; unavoidable complexity lives in one place, not with the reader.
- **Von Restorff Effect** — The odd one out is remembered. *ebla:* one distinct treatment for the active tab, selected TOC row, and primary action; don't make many things special.
- **Working Memory** — Temporary holding and manipulation of information. *ebla:* show current chapter and progress; keep labels and values visible while adjusting; don't require recalling earlier state.
- **Zeigarnik Effect** — Unfinished tasks are remembered better than completed ones. *ebla:* resume and progress make returning easy; never turn unfinished state into guilt or streaks.
