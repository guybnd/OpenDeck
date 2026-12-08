---
id: AIDECK-96
title: 'Field Notes hub: image upload into project threads (createFile 400)'
status: Grooming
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
