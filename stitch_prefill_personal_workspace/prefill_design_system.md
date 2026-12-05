---
name: "prefill — Pixel Terminal Workspace"
description: "Pure black-and-white, dark-mode-default pixel-art and terminal-inspired design system for prefill, a single-user connected workspace."
---

## Overview

**prefill** is a private, single-user desktop workspace uniting task/habit tracking, an Obsidian-style knowledge base with whiteboards, and encrypted journaling. The aesthetic is **pixel-art inspired, terminal + modern**: pure black and white surfaces, crisp `1px solid` borders, zero shadows, zero gradients, and square or `2px` pixel corners.

The interface is dense, keyboard-first, and calm. UI chrome, navigation, metadata, progress block bars (`[██████░░░░] 60%`), and keycap hints (`[q]`, `[⌘K]`, `[⌘O]`) use **JetBrains Mono**. Long-form writing in Notes and Journal uses **IBM Plex Sans** at `16px` for effortless reading. Color is strictly semantic: amber for focus, today, and `[[wikilinks]]`; green only for completed states; red only for overdue items; and tiny color dots for projects and tags.

## Colors

Pure black (`#000000`) anchors the primary canvas, stepped subtly through `#0A0A0A`, `#111111`, and `#181818` for sidebars, panels, and active cards. Crisp white (`#F5F5F5`) and neutral gray (`#A3A3A3`) provide high-legibility monochrome text. Semantic accents are used sparingly so every spot of color carries immediate meaning.

- **Primary (`#FFFFFF`):** High-contrast monochrome action buttons and active states.
- **Accent (`#F59E0B`):** Amber reserved exclusively for focus, "today" indicators, and `[[wikilinks]]`.
- **Success (`#22C55E`):** Green reserved exclusively for done/completed states.
- **Error (`#EF4444`):** Red reserved exclusively for overdue tasks and destructive actions.
- **Dots (`dot-blue`, `dot-purple`, `dot-cyan`, `dot-pink`):** Tiny 6px–8px pixel indicators for projects, areas, and tags.

```yaml
colors:
  surface: "#000000"
  on-surface: "#F5F5F5"
  surface-container-lowest: "#000000"
  surface-container-low: "#0A0A0A"
  surface-container: "#111111"
  surface-container-high: "#181818"
  surface-container-highest: "#222222"
  on-surface-variant: "#A3A3A3"
  outline: "#525252"
  outline-variant: "#262626"
  primary: "#FFFFFF"
  on-primary: "#000000"
  accent: "#F59E0B"
  on-accent: "#000000"
  accent-container: "#2A1700"
  on-accent-container: "#FBBF24"
  success: "#22C55E"
  on-success: "#000000"
  success-container: "#052E16"
  on-success-container: "#4ADE80"
  error: "#EF4444"
  on-error: "#000000"
  error-container: "#450A0A"
  on-error-container: "#F87171"
  dot-blue: "#3B82F6"
  dot-purple: "#A855F7"
  dot-cyan: "#06B6D4"
  dot-pink: "#EC4899"
```

## Typography

A dual-font technical pairing: **JetBrains Mono** powers all UI chrome, headings, tables, keycap shortcuts, code blocks, and dense lists, while **IBM Plex Sans** at `16px` (`26px` line height) gives Notes and Journal entries comfortable long-form readability. All numeric counters, dates, streaks, and progress percentages use `tabular-nums`.

```yaml
typography:
  headline-lg:
    fontFamily: "JetBrains Mono"
    fontSize: 20px
    fontWeight: 700
    lineHeight: 28px
    letterSpacing: -0.25px
  headline-md:
    fontFamily: "JetBrains Mono"
    fontSize: 16px
    fontWeight: 600
    lineHeight: 24px
    letterSpacing: 0px
  headline-sm:
    fontFamily: "JetBrains Mono"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 20px
    letterSpacing: 0px
  title-md:
    fontFamily: "JetBrains Mono"
    fontSize: 13px
    fontWeight: 600
    lineHeight: 18px
    letterSpacing: 0px
  body-writing:
    fontFamily: "IBM Plex Sans"
    fontSize: 16px
    fontWeight: 400
    lineHeight: 26px
    letterSpacing: 0px
  body-md:
    fontFamily: "JetBrains Mono"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 20px
    letterSpacing: 0px
  body-sm:
    fontFamily: "JetBrains Mono"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 18px
    letterSpacing: 0px
  label-lg:
    fontFamily: "JetBrains Mono"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0px
  label-sm:
    fontFamily: "JetBrains Mono"
    fontSize: 11px
    fontWeight: 500
    lineHeight: 14px
    letterSpacing: 0.25px
  micro:
    fontFamily: "JetBrains Mono"
    fontSize: 10px
    fontWeight: 500
    lineHeight: 14px
    letterSpacing: 0.5px
```

## Layout & Spacing

Desktop-first multi-pane application shell built on CSS Grid and Flexbox:
- **Left Ribbon:** `48px` fixed width (`Home`, `Track`, `Notes`, `Journal`, `Search`, `Graph`, `Settings`).
- **Left Sidebar:** `260px` fixed width, contextual to the active space.
- **Center Pane:** Fluid width (`flex-1 min-w-0`), featuring a `36px` top bar (`⌘K`, `+ Quick add [q]`), a `32px` multi-space tab bar, and scrollable workspace content.
- **Right Sidebar:** `300px` fixed width, collapsible, context-aware (Backlinks, Outline, Properties, Calendar, Habits).
- **Bottom Status Bar:** `26px` height, showing sync status (`Saved · Encrypted`) and active editor metrics (word count, cursor line/col).

A strict `4px` base grid (`4px`, `8px`, `12px`, `16px`, `24px`) keeps dense information aligned.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 12px
  gutter-lg: 16px
  gutter-xl: 24px
  section: 24px
  page-margin: 20px
```

## Elevation & Depth

Zero drop shadows, zero gradients, and zero backdrop blurs. All hierarchy is established through crisp `1px solid` hairline borders (`outline-variant` `#262626` for structural dividers and cards, `outline` `#525252` for active inputs, modals, and focused panes) and tonal surface stepping (`#000000` canvas vs. `#0A0A0A` sidebars vs. `#111111` cards).

## Shapes

Square corners (`0px`) or tiny `2px` pixel corners across every button, card, input, keycap, and heatmap cell. No pill buttons or large rounded radii.

```yaml
rounded:
  none: 0px
  sm: 2px
  DEFAULT: 2px
  md: 2px
  lg: 2px
  full: 9999px
```

## Motion & Micro-interaction

Instant, mechanical feedback (`80ms` state changes) with no decorative loops or layout-shifting animations.

```yaml
motion:
  state-change:
    duration: 80ms
    delay: 0ms
    timingFunction: linear
  surface-enter:
    duration: 120ms
    delay: 0ms
    timingFunction: ease-out
  surface-exit:
    duration: 80ms
    delay: 0ms
    timingFunction: ease-in
```

## Voice & Content Strategy

- **Tone:** Calm, terse, utilitarian, keyboard-first. No marketing fluff, no exclamation marks, no celebratory confetti.
- **Capitalisation:** Sentence case for headings, buttons, and labels (`Quick add`, `Show completed`, `One thing to change next week`).
- **Keyboard hints:** Always rendered in bordered pixel keycaps (`[q]`, `[⌘K]`, `[⌘O]`, `[p]`, `[d]`).
- **Progress & Activity:** Rendered as ASCII/Unicode block bars (`[██████░░░░] 60%`) and GitHub-style pixel heatmaps.
- **Dates & Numbers:** `Sun 6 Dec`, `2026-12-06`, `tabular-nums` on all counts and streaks.

## Components

Component implementations live as individual HTML sticker sheet files in
`components/`. Each file contains the canonical, styled HTML components with
`<!-- COMPONENT: name -->` comment markers. Read each file before use.

- **Button** → `@components/button.html` — `button-primary`, `button-icon`, `button-with-icon`
- **Card** → `@components/card.html` — `card-elevated`, `card-action`, `card-interactive`, `card-interactive-2`
- **Chip** → `@components/chip.html` — `chip-action`, `chip-input`, `chip-with-icon`
- **Input Field** → `@components/input-field.html` — `input-field-text`, `input-field-icon`
- **Tabs** → `@components/tabs.html` — `tabs-horizontal`, `tabs-with-icon`
