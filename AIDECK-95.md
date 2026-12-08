---
id: AIDECK-95
title: 'Field Notes hub: delivery-path spike'
status: In Progress
priority: None
effort: S
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-94
history:
  - type: activity
    user: Agent
    date: '2026-12-08T07:15:32.815Z'
    comment: Created ticket.
    id: a-2026-12-08t07-15-32-815z
  - type: activity
    user: Agent
    date: '2026-12-08T07:15:32.815Z'
    comment: Created as subtask of AIDECK-94.
    id: a-2026-12-08t07-15-32-815z
  - type: comment
    user: Agent
    comment: >-
      Mapped both paths from the app bundle, with no live tests yet. Guy: may I
      post one text message, "hub test: ignore", as you into the AI Dock project
      thread cmsg_01LrQmRCUprLC9gPPMHTigccTXfCcRvz817dnfWFGGYYzK through POST
      /v1/code/channels/{chan}/messages (and one small test PNG if the upload
      step works)? I also want to run a live clipboard-paste test in a new
      throwaway Code session; that needs desktop control approved on the PC.
    date: '2026-12-08T07:15:39.453Z'
    id: c-2026-12-08t07-15-39-453z
  - type: swimlane_change
    swimlane: require-input
    action: set
    user: Agent
    date: '2026-12-08T07:15:39.453Z'
    comment: >-
      Mapped both paths from the app bundle, with no live tests yet. Guy: may I
      post one text message, "hub test: ignore", as you into the AI Dock project
      thread cmsg_01LrQmRCUprLC9gPPMHTigccTXfCcRvz817dnfWFGGYYzK through POST
      /v1/code/channels/{chan}/messages (and one small test PNG if the upload
      step works)? I also want to run a live clipboard-paste test in a new
      throwaway Code session; that needs desktop control approved on the PC.
swimlane: require-input
needsAction: null
---
> **TL;DR:** Both delivery paths look doable. Posting text into a project thread is mapped out but not tested live, because that needs Guy's own OK. Images into a Code session work through a file path the session reads; clipboard paste is likely but untested. Video only works as stills.

## 1. Cloud project thread (reply into a thread) — mapped, not tested live
- Read from the Claude desktop app's own bundle (v18.35363, `ion-dist.asar`, function `sendChannelMessage`).
- Endpoint: `POST https://api.anthropic.com/v1/code/channels/{chan}/messages`.
- Same auth and headers as the aideck-projects mod (`$.session.authorize()`, `anthropic-version`, `x-organization-uuid`, `anthropic-beta: ccr-byoc-2025-07-29`, `anthropic-client-feature: ccr`).
- Body: `{ body, reply_to_message_id: <thread root cmsg_…>, client_message_id: <uuid> }`. Optional fields: `thread_name`, `mentioned_account_ids`, `device_signature`, `sender_timezone`.
- The app's keepalive send caps the JSON at 32 KB, so long notes may need splitting.
- Attachments: `attachments: [{ file_id | staged_upload_path, filename, mime_type, image_width, image_height }]`.
  - Staging starts with `POST …/{chan}/files:beginUpload {size_bytes, count, session_upload:{reply_to_message_id}}`, which returns `filesystem_id`.
  - The upload itself and the staged paths come from a host-side step not traced yet.
  - The app reads files in 16 MiB ranges.
  - So images look possible, but the upload step needs one more look.
- Risks:
  - Undocumented internal API that can change with any app update.
  - Projects with `device_protected` need a device signature the mod can't make. AI Dock's project is not protected.
  - A post shows as Guy and wakes the project's assistant.

## 2. Image into a Claude desktop Code session — likely works, not tested live
- The composer's paste handler reads `clipboardData.files` through an image filter (`isIntakeImageFile`: png, jpeg, gif, webp), so a CF_DIB or PNG on the clipboard plus Ctrl+V should attach it.
- Drag and drop is handled too.
- Today `plugins-shared/paste.rs` only handles text (CF_UNICODETEXT), and an image already on the clipboard is lost when it pastes.
- Steadier path, no UI involved: the hub saves the media to disk and sends the session text naming the path. Claude Code's Read tool views PNG, JPG, GIF and WEBP.
- Deep links (`claude://code/new`, `code/continue?session=…`, `code/needs-input`) carry no attachments.
- Video: not accepted in the prompt. Send frames grabbed with ffmpeg, plus a transcript.
- Image limits: the API's own image limits (about 5 MB, up to 8000 px); scale on the PC before sending.

## Not done (needs Guy)
- The live thread post ("hub test: ignore") and any test image upload: posting as Guy needs his own OK in chat.
- The live paste test: needs desktop control on the PC. Its approval prompt would hang while Guy is on his phone.
