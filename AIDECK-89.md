---
id: AIDECK-89
title: 'Deck chat keys: age, recency order, sticky dismissals, thread titles'
status: Ready
priority: High
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-02T16:07:03.821Z'
    comment: Created ticket.
    id: a-2026-12-02t16-07-03-821z
  - type: comment
    user: Agent
    comment: >-
      Merged in PR #66 (https://github.com/guybnd/OpenDeck/pull/66). Recency
      order; age on keys; 3-day cutoff; saved thread dismissals; RC sessions
      take the thread title. Waiting on Guy's look on the deck before Done.
    date: '2026-12-02T16:07:11.014Z'
    completionComment: true
    id: c-2026-12-02t16-07-11-014z
  - type: status_change
    from: In Progress
    to: Ready
    user: Agent
    date: '2026-12-02T16:07:11.014Z'
needsAction: null
---
> **TL;DR:** Chat/session keys now show how long ago each had activity, projects and chats sort by recency, resolved threads stay hidden until something new happens (even after a restart), chats quiet 3+ days drop off, and Remote Control sessions show their thread's title.

Guy's feedback (2026-12-03):
1. Age of last activity/reply on each key.
2. Dismissals persist until new activity on that chat.
3. Projects and chats ordered consistently by recency, with an age.
4. Keys showed the wrong title (not the thread's) and very old chats.

Shipped in PR #66 (claude plugin 0.22.0).
