# prefill — design brief

Source of truth: `stitch_prefill_personal_workspace/prefill_design_system.md` and the 26 screens beside it. This document records how the implementation applies that system.

## Direction

**Pixel terminal workspace.** Pure-black canvas, hairline structure, no shadows, no gradients, no decorative animation. The product should feel like a calm instrument: dense, keyboard-first, and legible for long writing sessions. Monochrome chrome; colour only as meaning.

## Tokens

- Canvas `#000000`; chrome `#0A0A0A`; cards/raised `#111111`; active `#181818`; highest `#222222`.
- Text `#F5F5F5`; muted `#A3A3A3`; outline `#525252`; hairline `#262626`.
- Amber `#F59E0B` = focus, today, wikilinks, active editing. Green `#22C55E` = done. Red `#EF4444` = overdue/destructive. Project dots: blue, purple, cyan, pink, amber, green, red.
- Type: JetBrains Mono for all chrome, headings, metadata, controls, counters; IBM Plex Sans for note and journal prose (16px/26px source size, 13px rendered in this UI). Tabular numerals for dates and counts.
- Shape: 0–2px radii. Borders are always `1px`. Elevation is tonal + hairline, never shadow.
- Spacing: 4px base grid. Page gutters 20px; card padding 12–16px; section gap 18–24px.
- Motion: 80ms linear state changes; 120ms ease-out surface entry. No loops.

## Shell

Fixed ribbon (48px) → contextual sidebar (260px) → fluid content → context rail (300px) → status bar (26px). The mobile/tablet layout collapses to a drawer; content remains usable at 360px. Tabs represent open spaces. The command palette (`⌘K`), quick add (`Q`), search (`/`) and save (`⌘S`) are global.

## Screens and component rules

- **Today** is a shortlist, not a backlog: focus tasks, due work, habit checks and a small journal/reading signal.
- **Lists** use flush card rows with hairline separators. Every empty state names the next action and offers a create/import route; no fake rows.
- **Notes** switch between Live (TipTap), Source (Markdown with line numbers and preview) and Reading. The editor column is capped for readability; the right rail carries properties, backlinks, outgoing links and embeds. Autosave state is always visible.
- **Journal** is deliberately quieter: one date, one entry, mood as a small semantic control, passcode lock as a full-surface gate. Body text is not indexed.
- **Whiteboards** use the full content area; the toolbar and inspector float on hairline surfaces. The below-canvas area carries linked notes and board facts.
- **Settings** uses a sticky section nav and stacked cards, combining overview and edit-in-place. Destructive actions sit at the end of the section, never next to primary actions.
- **Graph** is black with white/amber nodes, thin edges and an overlay empty state; filters live in a compact toolbar.
- **Forms** validate at the edge and preserve the user's input on failure through server redirects only where safe. Errors are terse sentences, not alerts.
- **Buttons** are square, monochrome. Primary = white fill/black text. Destructive = red outline. Ghost is for low-priority and icon actions. Icon-only buttons always have `aria-label` and `title`.
- **Progress** is an ASCII-like block bar, not a rounded meter. Heatmaps are 1px-gap pixel cells.

## Copy voice

Calm, terse, utilitarian. Sentence case. No exclamation marks, no celebration, no marketing. Empty states explain the purpose and the next physical action. Dates read `Sun 6 Dec` in prose and `2026-12-06` in data contexts. Buttons are verbs (`Capture`, `Triage`, `Log progress`, `Save review`).

## Accessibility

- One `h1` per page; landmarks via `header`, `nav`, `main`, `aside`.
- Focus is always visible (1px amber/white outline); no focus traps outside overlays.
- All form controls have labels or `aria-label`; icon-only controls have accessible names and tooltips.
- Colour is never the only signal: done/paused/locked/overdue also carry text badges.
- Dialogs/palettes close on Escape and restore focus to the trigger. Timers and autosave announce state in text.
- Reduced motion is respected: decorative transitions collapse, no animated loops.
- Writing surfaces use readable line height and contrast; body copy is 13px+ rendered, 16px in the design specification for prose.
