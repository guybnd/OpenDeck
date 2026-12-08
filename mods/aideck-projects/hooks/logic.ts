// Pure logic for the aideck-projects mod: no `$`, no I/O, so it is testable alone.

export const FEED_VERSION = 2
export const ACTION_VERSION = 1

export type ThreadStatus = 'needs_input' | 'failed' | 'working' | 'idle'
const LIVE: readonly string[] = ['needs_input', 'failed', 'working', 'idle']

export type Decision = { id: string; question: string; options: string[]; recommended: number | null }
export type FeedProject = { id: string; name: string; unread: boolean; deviceProtected: boolean }
export type FeedThread = {
  id: string
  project: string
  title: string
  status: ThreadStatus
  working: boolean
  unread: number
  lastActivity: string | null
  preview: string | null
  decision: Decision | null
}
export type Feed = { v: number; updatedAt: string; projects: FeedProject[]; threads: FeedThread[] }

type Row = Record<string, any>

const str = (v: unknown): string | undefined => (typeof v === 'string' && v.trim() !== '' ? v.trim() : undefined)
const num = (v: unknown): number | undefined => {
  const n = typeof v === 'string' ? Number(v) : v
  return typeof n === 'number' && Number.isFinite(n) ? n : undefined
}

/** One project row of GET /v1/code/channels into the feed's shape; null when unusable or archived. */
export function toProject(row: Row): FeedProject | null {
  const id = str(row?.id)
  if (!id || !id.startsWith('chan_') || row.archived_at) return null
  return { id, name: str(row.name) ?? id, unread: row.has_unread === true, deviceProtected: row.device_protected === true }
}

/** The thread's own name: a rename, else its bound session's title, else its status preview. */
export function threadTitle(row: Row): string {
  const bound = Array.isArray(row?.bound_sessions) ? row.bound_sessions : []
  const session = bound.map((b: Row) => str(b?.title)).find(Boolean)
  return str(row?.display_name) ?? session ?? str(row?.thread_preview) ?? 'Untitled thread'
}

/**
 * The rows of GET /v1/code/channels/{chan}/threads into feed threads.
 * `sections[]` are status buckets; resolved and archived are skipped.
 * `decisions` carries what an earlier thread read found, keyed by thread id.
 */
export function toThreads(project: string, list: Row, decisions: ReadonlyMap<string, Decision | null>): FeedThread[] {
  const out: FeedThread[] = []
  const seen = new Set<string>()
  for (const section of Array.isArray(list?.sections) ? list.sections : []) {
    const bucket = str(section?.status)
    if (!bucket || !LIVE.includes(bucket)) continue
    for (const row of Array.isArray(section.data) ? section.data : []) {
      const id = str(row?.thread_root_id) ?? str(row?.id)
      if (!id || seen.has(id)) continue
      seen.add(id)
      const status = (LIVE.includes(row.thread_status) ? row.thread_status : bucket) as ThreadStatus
      out.push({
        id,
        project,
        title: threadTitle(row),
        status,
        working: row.thread_any_session_working === true || status === 'working',
        unread: num(row.unread_count) ?? (row.has_unread === true ? 1 : 0),
        lastActivity: str(row.last_reply_at) ?? str(row.created_at) ?? null,
        preview: str(row.thread_preview) ?? null,
        decision: status === 'needs_input' ? decisions.get(id) ?? null : null,
      })
    }
  }
  return out
}

function noticeBody(row: Row): Row | null {
  if (row?.server_notice !== true || typeof row.body !== 'string') return null
  try {
    const b = JSON.parse(row.body)
    return b && typeof b === 'object' && !Array.isArray(b) ? b : null
  } catch {
    return null
  }
}

/**
 * The newest ask_decision card in a thread's messages that no later
 * tool:"decide" notice closed. A card's decision id is the card message's own id.
 */
export function openDecision(messages: readonly Row[]): Decision | null {
  const closed = new Set<string>()
  const cards: { at: string; d: Decision }[] = []
  for (const row of messages) {
    const b = noticeBody(row)
    if (!b || b.kind !== 'activity') continue
    if (b.tool === 'decide' && typeof b.decision_id === 'string') closed.add(b.decision_id)
    if (b.tool === 'ask_decision' && b.decision && typeof row.id === 'string') {
      const question = str(b.decision.question)
      const options = Array.isArray(b.decision.options) ? b.decision.options.map((o: Row) => str(o?.label)) : []
      if (!question || options.length < 2 || options.some((o: unknown) => o === undefined)) continue
      const rec = num(b.decision.recommended)
      cards.push({
        at: str(row.created_at) ?? '',
        d: { id: row.id, question, options, recommended: rec !== undefined && rec >= 0 && rec < options.length ? rec : null },
      })
    }
  }
  const open = cards.filter(c => !closed.has(c.d.id)).sort((a, b) => (a.at < b.at ? 1 : a.at > b.at ? -1 : 0))
  return open[0]?.d ?? null
}

export function buildFeed(now: number, projects: FeedProject[], threads: FeedThread[]): Feed {
  const order: Record<ThreadStatus, number> = { needs_input: 0, failed: 1, working: 2, idle: 3 }
  const sorted = [...threads].sort((a, b) => order[a.status] - order[b.status] || (b.lastActivity ?? '').localeCompare(a.lastActivity ?? ''))
  return { v: FEED_VERSION, updatedAt: new Date(now).toISOString(), projects, threads: sorted }
}

/** The feed minus its timestamp, to tell whether anything changed. */
export function feedKey(feed: Feed): string {
  return JSON.stringify({ p: feed.projects, t: feed.threads })
}

export function statusLine(feed: Feed): string {
  const need = feed.threads.filter(t => t.status === 'needs_input' || t.status === 'failed').length
  return `aideck: ${feed.projects.length} project${feed.projects.length === 1 ? '' : 's'}, ${need} need${need === 1 ? 's' : ''} you`
}

export type Action =
  | { v: 1; id: string; kind: 'choose'; project: string; decision: string; option: number }
  | { v: 1; id: string; kind: 'resolve'; project: string; thread: string }
export type Verdict = { ok: true; action: Action } | { ok: false; id: string | null; error: string }

export const ACTION_ID = /^[A-Za-z0-9_-]{1,64}$/

/** Checks an action file's JSON against the latest feed: the decision must be open and the option in range. */
export function checkAction(raw: unknown, feed: Feed | null): Verdict {
  const a = raw as Row
  const id = typeof a?.id === 'string' && ACTION_ID.test(a.id) ? a.id : null
  if (!a || typeof a !== 'object' || a.v !== ACTION_VERSION) return { ok: false, id, error: 'bad version' }
  if (!id) return { ok: false, id, error: 'bad id' }
  if (a.kind !== 'choose' && a.kind !== 'resolve') return { ok: false, id, error: 'unknown kind' }
  if (typeof a.project !== 'string' || !a.project.startsWith('chan_')) return { ok: false, id, error: 'bad project' }
  if (a.kind === 'resolve') {
    // Resolve a thread (deck project view). Needs no feed: the thread may already be gone from it.
    if (typeof a.thread !== 'string' || !/^cmsg_[A-Za-z0-9]{1,64}$/.test(a.thread)) return { ok: false, id, error: 'bad thread' }
    return { ok: true, action: { v: 1, id, kind: 'resolve', project: a.project, thread: a.thread } }
  }
  if (typeof a.decision !== 'string' || !a.decision.startsWith('cmsg_')) return { ok: false, id, error: 'bad decision' }
  if (!Number.isInteger(a.option)) return { ok: false, id, error: 'bad option' }
  if (!feed) return { ok: false, id, error: 'no feed yet' }
  const thread = feed.threads.find(t => t.project === a.project && t.decision?.id === a.decision)
  if (!thread?.decision) return { ok: false, id, error: 'decision not open' }
  if (a.option < 0 || a.option >= thread.decision.options.length) return { ok: false, id, error: 'option out of range' }
  return { ok: true, action: { v: 1, id, kind: 'choose', project: a.project, decision: a.decision, option: a.option } }
}

export type Lock = { session: string; at: number; nonce: string }
export const LOCK_STALE_MS = 30_000

export function parseLock(text: string | undefined): Lock | null {
  if (!text) return null
  try {
    const l = JSON.parse(text)
    return typeof l?.session === 'string' && typeof l.at === 'number' && typeof l.nonce === 'string' ? l : null
  } catch {
    return null
  }
}

/** Whether this session may write the lock: free, stale, released, or already its own. */
export function mayTakeLock(lock: Lock | null, me: string, now: number): boolean {
  return !lock || lock.session === '' || lock.session === me || now - lock.at > LOCK_STALE_MS
}

/** Wait before the next try after `fails` failures in a row: 10 s doubling, at most 5 minutes. */
export function backoffMs(fails: number): number {
  return fails <= 0 ? 0 : Math.min(300_000, 10_000 * 2 ** (fails - 1))
}

// ---- posts (Field Notes hub: text and an optional image into a project thread) ----

export type PostImage = { path: string; mime: string; width: number | null; height: number | null }
export type Post = { v: 1; id: string; kind: 'post'; project: string; thread: string; text: string; image: PostImage | null }
export type PostVerdict = { ok: true; post: Post } | { ok: false; id: string | null; error: string }

/** The app sends a message as at most 32 KB of JSON; the text stays well under that. */
export const POST_MAX_TEXT_BYTES = 30_000
export const IMAGE_MIME: readonly string[] = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']
/** $.fs.read and $.http.fetch carry at most 4 MiB; leave room for the multipart wrapping. */
export const POST_MAX_IMAGE_BYTES = 4 * 1024 * 1024 - 16 * 1024

const utf8Len = (s: string) => new TextEncoder().encode(s).length

/** Checks a posts\<id>.json request. Needs no feed: the thread may be idle and off it. */
export function checkPost(raw: unknown): PostVerdict {
  const a = raw as Row
  const id = typeof a?.id === 'string' && ACTION_ID.test(a.id) ? a.id : null
  if (!a || typeof a !== 'object' || a.v !== ACTION_VERSION) return { ok: false, id, error: 'bad version' }
  if (!id) return { ok: false, id, error: 'bad id' }
  if (a.kind !== 'post') return { ok: false, id, error: 'unknown kind' }
  if (typeof a.project !== 'string' || !/^chan_[A-Za-z0-9]{1,64}$/.test(a.project)) return { ok: false, id, error: 'bad project' }
  if (typeof a.thread !== 'string' || !/^cmsg_[A-Za-z0-9]{1,64}$/.test(a.thread)) return { ok: false, id, error: 'bad thread' }
  const text = typeof a.text === 'string' ? a.text.replace(/\0/g, '').trim() : ''
  if (text === '') return { ok: false, id, error: 'empty text' }
  if (utf8Len(text) > POST_MAX_TEXT_BYTES) return { ok: false, id, error: 'text too long' }
  let image: PostImage | null = null
  if (a.image !== undefined && a.image !== null) {
    const i = a.image as Row
    if (typeof i?.path !== 'string' || i.path.trim() === '') return { ok: false, id, error: 'bad image path' }
    if (!IMAGE_MIME.includes(i.mime)) return { ok: false, id, error: 'image type not supported' }
    const dim = (v: unknown) => (Number.isInteger(v) && (v as number) > 0 ? (v as number) : null)
    image = { path: i.path, mime: i.mime, width: dim(i.width), height: dim(i.height) }
  }
  return { ok: true, post: { v: 1, id, kind: 'post', project: a.project, thread: a.thread, text, image } }
}

export type Staged = { path: string; session?: boolean; filename: string; mime: string; width: number | null; height: number | null }

/** POST /v1/code/channels/{chan}/messages body: a reply in the thread, with the staged image if any. */
export function messageBody(post: Post, clientMessageId: string, staged: Staged | null): Row {
  return {
    body: post.text,
    reply_to_message_id: post.thread,
    client_message_id: clientMessageId,
    ...(staged && {
      attachments: [{
        staged_upload_path: staged.path,
        filename: staged.filename,
        mime_type: staged.mime,
        ...(staged.width !== null && staged.height !== null && { image_width: staged.width, image_height: staged.height }),
      }],
    }),
  }
}

export type Grant = { filesystemId: string; jwt: string; path: string; maxBytes: number | null }

/** The files:beginUpload answer, read as the app reads it; null when unusable. */
export function grantFrom(g: Row): Grant | null {
  const fs = str(g?.filesystem_id)
  const jwt = str(g?.filestore_jwt)
  const first = typeof g?.upload_path === 'string' && g.upload_path.startsWith('/') ? g.upload_path : undefined
  const paths = Array.isArray(g?.upload_paths) ? g.upload_paths.filter((p: unknown) => typeof p === 'string' && p.startsWith('/')) : []
  const path = paths[0] ?? first
  if (!fs || !jwt || !path) return null
  const max = num(g?.max_bytes)
  return { filesystemId: fs, jwt, path, maxBytes: max !== undefined && max > 0 ? max : null }
}

/** POST /v1/filestore/fs/createFile body: a "params" JSON part and the "file" part. */
export function multipart(boundary: string, params: Row, file: Uint8Array, filename: string, mime: string): Uint8Array {
  const safe = filename.replace(/["\r\n\\]/g, '_')
  const head = `--${boundary}\r\nContent-Disposition: form-data; name="params"\r\nContent-Type: application/json\r\n\r\n${JSON.stringify(params)}\r\n`
    + `--${boundary}\r\nContent-Disposition: form-data; name="file"; filename="${safe}"\r\nContent-Type: ${mime}\r\n\r\n`
  const enc = new TextEncoder()
  const a = enc.encode(head)
  const z = enc.encode(`\r\n--${boundary}--\r\n`)
  const out = new Uint8Array(a.length + file.length + z.length)
  out.set(a, 0)
  out.set(file, a.length)
  out.set(z, a.length + file.length)
  return out
}

/** A failed createFile, named as the app names it. */
export function uploadError(status: number, text: string): string {
  if (status === 413) return 'too_large'
  if (status === 429) return 'rate_limited'
  if (status === 401 || status === 403) return 'credential'
  if (status === 400 && /exceeded maximum (filesystem )?size limit/.test(text)) return 'storage_full'
  return `http ${status}`
}

/** Width and height from a PNG's IHDR; null for anything else. */
export function pngSize(b: Uint8Array): { width: number; height: number } | null {
  const sig = [137, 80, 78, 71, 13, 10, 26, 10]
  if (b.length < 24 || sig.some((v, i) => b[i] !== v)) return null
  if (String.fromCharCode(b[12], b[13], b[14], b[15]) !== 'IHDR') return null
  const u32 = (o: number) => ((b[o] << 24) >>> 0) + (b[o + 1] << 16) + (b[o + 2] << 8) + b[o + 3]
  const width = u32(16)
  const height = u32(20)
  return width > 0 && height > 0 ? { width, height } : null
}

/** A v4 UUID from 16 random bytes. */
export function uuid(r: Uint8Array): string {
  const b = Uint8Array.from(r.slice(0, 16))
  b[6] = (b[6] & 0x0f) | 0x40
  b[8] = (b[8] & 0x3f) | 0x80
  const h = Array.from(b, x => x.toString(16).padStart(2, '0')).join('')
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`
}

export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() || 'image'
}
/** A file name's lower-case extension with its dot ("" for none): session uploads add it to the grant's path, as the app does. */
export function extOf(name: string): string {
  return /\.[a-z0-9]{1,16}$/.exec(name.toLowerCase())?.[0] ?? ''
}
