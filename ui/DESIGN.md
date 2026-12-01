---
name: Shakedown
description: Test bench for multi-agent systems in simulated worlds
colors:
  primary: "#1B1815"      # the main action on a screen (dark theme: #F6F2EB)
  on-primary: "#FDFCFA"
  accent: "#A94F1B"       # selection, focus, the active tab; never decoration
  ink: "#1B1815"          # body text
  muted: "#514A42"        # secondary text
  faint: "#766E64"        # metadata only, never sentences
  background: "#F6F4F0"
  surface: "#FDFCFA"      # cards, inputs, menus
  line: "#E3DDD3"
  ok: "#3D8B5A"           # passed checks only
  alarm: "#A3361F"        # failures and errors only
  # every value, light and dark: ui/src/styles/index.css
typography:               # Tailwind: text-display, text-lg, text-sm, text-label, text-xs
  display: { fontFamily: Instrument Serif, fontSize: 2rem, lineHeight: 1.125 }
  heading: { fontFamily: Instrument Sans, fontSize: 1rem, fontWeight: 600 }
  body:    { fontFamily: Instrument Sans, fontSize: 0.875rem, lineHeight: 1.43 }  # 1rem on phones
  label:   { fontFamily: Instrument Sans, fontSize: 0.8125rem, fontWeight: 600 }
  small:   { fontFamily: Instrument Sans, fontSize: 0.75rem }
  mono:    { fontFamily: IBM Plex Mono, fontSize: 0.75rem }
rounded: { sm: 4px, md: 8px }   # Tailwind: rounded-sm (and rounded, rounded-md) 4px; rounded-lg 8px
spacing: { xs: 4px, sm: 8px, md: 12px, lg: 16px, xl: 24px, 2xl: 32px, 3xl: 40px, 4xl: 64px }  # Tailwind 1 2 3 4 6 8 10 16
components:
  button-primary: { backgroundColor: "{colors.primary}", textColor: "{colors.on-primary}", rounded: "{rounded.sm}", height: 36px }
  tab-active: { textColor: "{colors.ink}", underline: "2px {colors.accent}" }
---

## Overview

People come here to find out whether their agents work. The data is the screen: names,
figures, results. Everything else is quiet. Simple first, deeper where someone asks for it.

## Colors

- Primary (the ink-filled button) is only for the main action on a screen.
- Copper is for selection and focus: the active tab, a selected row, a focus ring.
- Green only for passed, red only for failed or errors. Everything else is ink, muted or faint.
- No gradients, glows or frosted glass. No pure white or pure black.

## Typography

- Instrument Serif for page titles only. Instrument Sans for everything else.
- Five sizes: display 32, heading 16, body 14, label 13, small 12. Nothing under 12px.
- Body text is 16px on phones (the `text-sm` token grows there by itself).
- Sentence case everywhere. No all-caps labels.

## Layout

- Only values from the spacing scale. If something needs 18px, use 16.
- Gaps inside a group are smaller than gaps between groups.
- Failures and what needs attention come first; the rest folds behind one line.
- One column on phones. Lines of text no wider than about 70 characters.

## Shapes

- 4px corners on buttons, inputs, chips and tabs. 8px on cards, panels, menus and dialogs.
- Only status dots and avatars are round.

## Components

- Buttons: one primary per screen. Secondary is the outlined default. Everything else is a
  ghost button or a text link. Buttons say what happens ("Deploy experiment").
- Views of one thing (Watch, Timeline, Compare) are tabs: `Tabs`, or `TabLinks` when each view is
  a page. Never a row of buttons.
- Cards (`Card`, `Panel`) only for separate things you open: a run, an experiment, a world. A
  section of a page is `Section`: a heading and its content, no border.
- Icons: Lucide, 16px. Status marks are Lucide too (`StatusMark`, `MarkIcon`), never characters.
- Explanations live in a `Hint` on the title or label, not on screen; long detail in `<details>`.
- Tap targets are 44px tall on phones (buttons and tabs grow by themselves).

## Do's and Don'ts

- Do reuse Button, Card, Section, Tabs and StatusMark before making new ones.
- Do keep text contrast at 4.5:1 or more in both themes.
- Don't add colours, text sizes, spacing values or corner radii. The lint rule rejects one-off
  sizes (`text-[11px]`, `p-[18px]`, `gap-1.5`); ask first if the scale really lacks a step.
- Don't put every section in the same bordered card.

## Voice

- Plain and short. Sentence case. No "Oops", no "Submit".
- A failure says what went wrong in at most four words on screen; the full error on hover.
