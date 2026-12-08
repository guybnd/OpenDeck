---
id: AIDECK-96
title: 'Field Notes hub: image upload into project threads (createFile 400)'
status: Done
priority: None
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-94
history:
  - type: activity
    user: Agent
    date: '2026-12-08T08:07:35.147Z'
    comment: Created ticket.
    id: a-2026-12-08t08-07-35-147z
  - type: activity
    user: Agent
    date: '2026-12-08T08:07:35.147Z'
    comment: Created as subtask of AIDECK-94.
    id: a-2026-12-08t08-07-35-147z
  - type: comment
    user: Agent
    comment: >-
      Host found in the app code (app.asar). The desktop app builds every
      filestore and /v1/code/devices URL on Ewt(), its claude.ai host, for
      example `${Ewt()}/v1/filestore/fs/readFile` with the filestore JWT as
      token. So createFile should go to
      https://claude.ai/v1/filestore/fs/createFile, not api.anthropic.com
      (that's where we got the 400). The fix is one line: FILESTORE_HOSTS =
      ['https://claude.ai', 'https://api.anthropic.com'] in
      mods/aideck-projects/hooks/register.ts. Retry blocked: the PC session's
      safety check refused the second test-PNG post, because the approval came
      relayed rather than in Guy's own words. Nothing was posted or changed.
    date: '2026-12-08T08:11:11.351Z'
    selfAttested: true
    id: c-2026-12-08t08-11-11-351z
  - type: comment
    user: Agent
    comment: >-
      Two test-PNG attempts, approved by Guy in the thread at 08:30Z ("Post the
      pic test"). No image was posted.

      1. claude.ai/v1/filestore/fs/createFile → 403: Cloudflare's "Just a
      moment…" bot challenge. Not usable from the mod, and not to be bypassed.

      2. api.anthropic.com/v1/filestore/fs/createFile → 400
      {"code":"invalid_argument","message":"file missing from multipart form
      data"}. So api.anthropic.com is the right host: it reads the form, accepts
      the JWT and finds the params, but not the file part.

      Next suspects: how $.http.fetch sends a `{base64}` body with our own
      multipart content-type (check whether it rewrites the content-type or the
      bytes), or the file part's headers. The mod's multipart builder is
      unit-tested; compare it byte for byte with what the host sends (for
      example against a local echo server). The host change was dropped, so main
      is unchanged. Stays in Grooming.
    date: '2026-12-08T08:32:24.866Z'
    selfAttested: true
    id: c-2026-12-08t08-32-24-866z
  - type: comment
    user: Agent
    comment: >-
      Image posting works. The cause was the PATH `claude` CLI (2.1.319), which
      sends a `{base64}` fetch body as the text "[object Object]". The desktop
      app's Claude Code 2.1.335 sends the multipart body correctly, verified
      byte for byte against a local echo server. One live post went through with
      that build: status 200, message
      cmsg_01LrQmRCUprLC9gPPMHTigcc8CWQvT8cZVcuTpcNCR8caP in the thread,
      filestore on api.anthropic.com. No code change was needed. The README now
      records the 2.1.335+ requirement (PR 73, merged).
    date: '2026-12-08T08:46:46.520Z'
    completionComment: true
    id: c-2026-12-08t08-46-46-520z
  - type: status_change
    from: Grooming
    to: Ready
    user: Agent
    date: '2026-12-08T08:46:46.520Z'
  - type: comment
    user: Agent
    comment: >-
      Images post into project threads from mod 0.3.0 when it runs on Claude
      Code 2.1.335 or later. README note shipped in PR 73.
    completionComment: true
    date: '2026-12-08T08:46:48.756Z'
    id: c-2026-12-08t08-46-48-756z
  - type: status_change
    from: Ready
    to: Done
    user: Agent
    date: '2026-12-08T08:46:49.261Z'
needsAction: null
baselineCommit: 66fa804dd15984ad52f3a45370ea8f989aad45ed
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/73'
swimlane: null
diffSummary:
  - file: docs/fork/PLAN.md
    additions: 1
    deletions: 0
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/Cargo.lock
    additions: 1
    deletions: 1
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/Cargo.toml
    additions: 1
    deletions: 1
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/assets/manifest.json
    additions: 1
    deletions: 1
  - file: >-
      plugins/com.guybnd.aideck.whisper.sdPlugin/assets/propertyInspector/ptt.html
    additions: 15
    deletions: 1
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/src/main.rs
    additions: 37
    deletions: 0
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/src/transcribe.rs
    additions: 88
    deletions: 1
  - file: scripts/fork/tests/nativePanels_test.ts
    additions: 3
    deletions: 0
  - file: src/components/fork/NativeInspector.svelte
    additions: 9
    deletions: 1
  - file: src/lib/fork/nativePanels.ts
    additions: 6
    deletions: 0
---
> **TL;DR:** The mod can post text into a thread, but images don't work yet. The server refused the thread's own upload, and the project-upload fallback failed at the filestore step with a 400. Find the right host or headers for createFile, and say how images otherwise reach a thread.

## Where it stands (mod 0.3.0, PR #72)
- `files:beginUpload {size_bytes, session_upload:true, reply_to_message_id}` → 400 "a large file can't be attached here right now".
- `files:beginUpload {size_bytes}` (project upload) → a grant.
- `POST https://api.anthropic.com/v1/filestore/fs/createFile` (multipart params + file, Bearer filestore_jwt, x-organization-uuid) → 400. The error text wasn't kept on that run; the result file now keeps it.
- The app calls createFile at a relative URL, so the host is the page's origin (maybe claude.ai). Untested.

## Next
- Read the 400 text from one retry (Guy OKs the retry), then try claude.ai as the host.
- Check whether small images take another route (`file_id` attachments).
- Fallback for the hub: save the picture on the PC and post its path as text.
