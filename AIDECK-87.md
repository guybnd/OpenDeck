---
id: AIDECK-87
title: Calendar deck page
status: Grooming
priority: None
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-82
history:
  - type: activity
    user: Agent
    date: '2026-12-02T03:20:56.087Z'
    comment: Created ticket.
    id: a-2026-12-02t03-20-56-087z
  - type: activity
    user: Agent
    date: '2026-12-02T03:20:56.087Z'
    comment: Created as subtask of AIDECK-82.
    id: a-2026-12-02t03-20-56-087z
  - type: activity
    user: Agent
    date: '2026-12-02T03:24:25.242Z'
    comment: Updated description.
    id: a-2026-12-02t03-24-25-242z
  - type: comment
    user: Agent
    comment: >-
      Guy confirmed Google Calendar as the provider (2026-12-02). Read-only
      OAuth scope, opt-in, off by default.
    date: '2026-12-02T03:24:26.043Z'
    selfAttested: true
    id: c-2026-12-02t03-24-26-043z
---
> TL;DR: A deck page showing your next 3 meetings with countdown rings; press Join to open the call link.

Guy picked **Build** on 2026-12-02 from the pick page https://claude.ai/artifact/6C7vZX28aWi6T5FP2rcnUt (section 2, Calendar).

## Layout
- **Keys:** next 3 events (countdown ring, title, start time); **Join** key (opens the Meet/Zoom/Teams link in the next event, turns green within 5 min); events left today; next free block.
- **Big knob:** turn scrolls the day; press opens the calendar.
- **Alerts:** ring turns amber at 5 min; chime at 1 min via the existing notify settings.

## Constraints
- Needs a **read-only calendar sign-in**: opt-in network feature, **off by default** (fork rule: no network calls by default).
- **Provider: Google Calendar (Guy confirmed 2026-12-02), read-only OAuth scope, opt-in, off by default.**
- Build **after the page switcher (AIDECK-83) lands**.

Not picked from the same page (no tickets): smart home, Discord, capture, weather, game mode, macros, tickers.
