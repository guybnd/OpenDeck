# aideck-projects (Claude Code mod)

Feeds the AI Dock deck with Claude Code **project threads** and answers their **decision cards**.

The mod uses the session's own Claude sign-in (`$.session.authorize()`) against
`https://api.anthropic.com/v1/code/channels…`. Every request carries `anthropic-version: 2023-06-01`
and `x-organization-uuid` (read from `~/.claude.json` → `oauthAccount.organizationUuid`).

Not installed by default. To try it in one session:

```powershell
$env:CLAUDE_CODE_ENABLE_FUNCTION_HOOKS = '1'
claude --plugin-dir E:\Git\aideck\mods\aideck-projects
```

## Files (`D` = `%LOCALAPPDATA%\aideck\projects`)

| File | Who writes | What |
| --- | --- | --- |
| `D\lock.json` | mod | `{session, at, nonce}`: the one session that polls. Refreshed every 10 s, taken over after 30 s, released (`session: ""`) at session end. |
| `D\state.json` | mod | The feed, written atomically (temp file + rename) on change and at least every 30 s. |
| `D\actions\<any>.json` | deck | A request: `{"v":1,"id":"<[A-Za-z0-9_-]{1,64}>","kind":"choose","project":"chan_…","decision":"cmsg_…","option":0}` |
| `D\actions\<any>.json` | deck | Or resolve a thread (deck project view): `{"v":1,"id":"…","kind":"resolve","project":"chan_…","thread":"cmsg_… (root)"}` → `PATCH /v1/code/channels/{chan}/threads/{root}` with `{"resolved":true}`, the app's own Resolve (sent with the app's `anthropic-beta: ccr-byoc-2025-07-29` and `anthropic-client-feature: ccr`). |
| `D\results\<id>.json` | mod | `{"id","ok","status","error","at"}`. The action file is removed. |

### state.json (v 2)

```json
{
  "v": 2,
  "updatedAt": "2026-12-01T13:14:50.150Z",
  "projects": [{ "id": "chan_…", "name": "AI Dock", "unread": false, "deviceProtected": false }],
  "threads": [{
    "id": "cmsg_… (thread root)", "project": "chan_…", "title": "Make deck session keys readable",
    "status": "needs_input | failed | working | idle", "working": false, "unread": 0,
    "lastActivity": "ISO", "preview": "status line or null",
    "decision": null
  }]
}
```

`decision`, when a `needs_input` thread has an unanswered card:
`{ "id": "cmsg_… (the card)", "question": "…", "options": ["A", "B"], "recommended": 1 }` (`recommended` may be null).

Threads are sorted needs_input, failed, working, idle, then newest first. Resolved and archived threads are left out.

### Field mapping (API → feed)

| Feed | API |
| --- | --- |
| `projects[]` | `GET /v1/code/channels?scope=joined&include_archived=false&limit=100` → `data[]`: `id`, `name`, `has_unread`, `device_protected` |
| `threads[]` | `GET /v1/code/channels/{chan}/threads?section_limit=25` → `sections[]` (status buckets) → `data[]` rows |
| `id` | `thread_root_id` (else `id`) |
| `title` | `display_name` (a rename) → `bound_sessions[0].title` → `thread_preview` → "Untitled thread" |
| `status` | row `thread_status`, else the section's `status` |
| `working` | `thread_any_session_working` (or status `working`) |
| `unread` | `unread_count`, else `has_unread` as 1/0 |
| `lastActivity` | `last_reply_at` → `created_at` |
| `preview` | `thread_preview` |
| `decision` | `GET …/threads/{root}?newest_first=true&limit=50`: newest server-notice message whose body is `{kind:"activity", tool:"ask_decision", decision:{question, options[{label}], recommended}}` with no later `{tool:"decide", decision_id}` notice for it. Its id is the card message's id. Fetched only for `needs_input` threads, cached by `last_reply_at`. |

### Answering

An action is honoured only when its decision is open in the current feed and `option` is in range;
otherwise the result says why (`decision not open`, `option out of range`, …). The mod claims the file
by renaming it to `.taking`, then calls
`POST /v1/code/channels/{project}/decisions/{decision}/choose {"option_index": option}` and refreshes that
project at once. Projects marked `deviceProtected` may refuse it (the web app signs these with a device key;
the mod can't).

## Limits

- Polling: channels every 60 s, each project's threads about every 10 s (at most 3 project reads per 2 s tick),
  backing off 10 s doubling to 5 min on errors. A 401 is retried once after 2 s.
- The server returns only the first page of each section (idle is cut at about 5). Paging isn't followed yet.
- Never logs tokens or message bodies. Errors go to the debug log as `aideck-projects <where>: …`.

## Tests

```powershell
claude plugin validate mods\aideck-projects
claude plugin test mods\aideck-projects
```
