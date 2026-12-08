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
    comment: Created as subtask of AIDECK-94.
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
