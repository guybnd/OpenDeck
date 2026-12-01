import type { EngineInterface, Register } from 'claude-code'
import {
  backoffMs, buildFeed, checkAction, type Decision, type Feed, feedKey, type FeedProject, type FeedThread,
  type Lock, mayTakeLock, openDecision, parseLock, statusLine, toProject, toThreads,
} from './logic'

// Feeds the AI Dock deck with Claude Code project threads and answers decision cards.
// One session polls (leader, via lock.json); the rest only show the status line.
// Writes: D/state.json (feed), D/results/<id>.json. Reads: D/actions/*.json.
// Never logs tokens or message bodies.

const API = 'https://api.anthropic.com'
const TICK_MS = 2_000
const LOCK_REFRESH_MS = 10_000
const CHANNELS_EVERY_MS = 60_000
const THREADS_EVERY_MS = 10_000
const MIN_ROUND_MS = 5_000
const HEARTBEAT_MS = 30_000
const MAX_PROJECT_READS_PER_TICK = 3

type $ = EngineInterface
type HttpErr = { status: number }

// module state; a hot reload starts it over
let dir = ''
let sep = '\\'
let isWindows = true
let me = ''
let nonce = ''
let org: string | undefined
let leader = false
let lockAt = 0
let busy = false
let lastRound = 0
let channelsAt = 0
let channelFails = 0
let lastWriteAt = 0
let lastKey = ''
let feed: Feed | null = null
let projects: FeedProject[] = []
const threadsBy = new Map<string, FeedThread[]>()
const projectAt = new Map<string, number>()
const projectFails = new Map<string, number>()
// per thread: last_reply_at seen and the decision found then
const decisionCache = new Map<string, { stamp: string; decision: Decision | null }>()
let timer: { cancel: () => void } | undefined

const path = (...parts: string[]) => [dir, ...parts].join(sep)

function headers(app = false): Record<string, string> {
  const h: Record<string, string> = { accept: 'application/json', 'anthropic-version': '2023-06-01' }
  if (org) h['x-organization-uuid'] = org
  // The Claude app's own default headers, sent on thread updates (resolve) like the app does.
  if (app) { h['anthropic-beta'] = 'ccr-byoc-2025-07-29'; h['anthropic-client-feature'] = 'ccr' }
  return h
}

/** One API call; a 401 is retried once after 2 s. Rejects `{ status }` on a non-2xx. */
async function api($: $, method: 'GET' | 'POST' | 'PATCH', url: string, body?: unknown): Promise<any> {
  for (let attempt = 0; attempt < 2; attempt++) {
    const auth = (await $.session.authorize())?.handle
    if (!auth) throw { status: 0 } satisfies HttpErr
    const h = headers(method === 'PATCH')
    if (body !== undefined) h['content-type'] = 'application/json'
    const res = await $.http.fetch(API + url, { method, headers: h, auth, ...(body !== undefined && { body: JSON.stringify(body) }) })
    if (res.ok) return res.text ? JSON.parse(res.text) : {}
    if (res.status === 401 && attempt === 0) { await $.clock.sleep(2_000); continue }
    let reason = ''
    try { reason = String(JSON.parse(res.text)?.error?.message ?? '').slice(0, 160) } catch { /* ignore */ }
    throw { status: res.status, reason }
  }
}

async function run($: $, argv: string[]): Promise<boolean> {
  try { return (await $.process.run(argv, { timeoutMs: 10_000 })).exitCode === 0 } catch { return false }
}
const move = ($: $, from: string, to: string) =>
  run($, isWindows ? ['cmd', '/d', '/c', 'move', '/y', from, to] : ['mv', '-f', from, to])
const remove = ($: $, file: string) => run($, isWindows ? ['cmd', '/d', '/c', 'del', '/f', '/q', file] : ['rm', '-f', file])

/** Writes beside the target, then renames over it, so a reader never sees half a file. */
async function writeAtomic($: $, file: string, text: string) {
  const tmp = `${file}.${nonce}.tmp`
  await $.fs.write(tmp, text)
  if (!(await move($, tmp, file))) { await $.fs.write(file, text); await remove($, tmp) }
}

async function readJson(file: string, $: $): Promise<any> {
  try { return JSON.parse(await $.fs.read(file)) } catch { return undefined }
}

// ---- leader election -------------------------------------------------------

async function electOrRefresh($: $, now: number) {
  const lockFile = path('lock.json')
  let lock: Lock | null = null
  try { lock = parseLock(await $.fs.read(lockFile)) } catch { /* ignore */ }
  if (leader && lock && lock.nonce !== nonce && now - lock.at <= 30_000) { leader = false; return }
  if (leader && now - lockAt < LOCK_REFRESH_MS) return
  if (!mayTakeLock(lock, me, now) && !leader) return
  await $.fs.write(lockFile, JSON.stringify({ session: me, at: now, nonce } satisfies Lock))
  await $.clock.sleep(300)
  let back: Lock | null = null
  try { back = parseLock(await $.fs.read(lockFile)) } catch { /* ignore */ }
  const was = leader
  leader = back?.nonce === nonce
  if (leader) lockAt = now
  if (leader && !was) { channelsAt = 0; lastKey = '' }
}

async function release($: $) {
  if (!leader) return
  leader = false
  try {
    const lock = parseLock(await $.fs.read(path('lock.json')))
    if (lock?.nonce === nonce) await $.fs.write(path('lock.json'), JSON.stringify({ session: '', at: 0, nonce: '' } satisfies Lock))
  } catch { /* ignore */ }
}

// ---- polling ---------------------------------------------------------------

async function pollChannels($: $, now: number) {
  if (channelsAt && now - channelsAt < CHANNELS_EVERY_MS + backoffMs(channelFails)) return
  channelsAt = now
  try {
    const j = await api($, 'GET', '/v1/code/channels?scope=joined&include_archived=false&limit=100')
    projects = (Array.isArray(j?.data) ? j.data : []).map(toProject).filter((p: FeedProject | null): p is FeedProject => p !== null)
    const ids = new Set(projects.map(p => p.id))
    for (const id of [...threadsBy.keys()]) if (!ids.has(id)) threadsBy.delete(id)
    channelFails = 0
  } catch (err) {
    note($, 'channels', err)
    channelFails++
  }
}

async function decisionFor($: $, project: string, t: FeedThread, stamp: string): Promise<Decision | null> {
  const cached = decisionCache.get(t.id)
  if (cached && cached.stamp === stamp) return cached.decision
  const j = await api($, 'GET', `/v1/code/channels/${encodeURIComponent(project)}/threads/${encodeURIComponent(t.id)}?newest_first=true&limit=50`)
  const decision = openDecision(Array.isArray(j?.data) ? j.data : [])
  decisionCache.set(t.id, { stamp, decision })
  return decision
}

async function pollProject($: $, project: string, now: number) {
  projectAt.set(project, now)
  try {
    const list = await api($, 'GET', `/v1/code/channels/${encodeURIComponent(project)}/threads?section_limit=25`)
    const first = toThreads(project, list, new Map())
    const decisions = new Map<string, Decision | null>()
    for (const t of first) {
      if (t.status !== 'needs_input') continue
      try { decisions.set(t.id, await decisionFor($, project, t, t.lastActivity ?? '')) } catch { /* ignore */ }
    }
    threadsBy.set(project, toThreads(project, list, decisions))
    projectFails.set(project, 0)
  } catch (err) {
    note($, 'threads', err)
    projectFails.set(project, (projectFails.get(project) ?? 0) + 1)
  }
}

async function publish($: $, now: number) {
  feed = buildFeed(now, projects, projects.flatMap(p => threadsBy.get(p.id) ?? []))
  const key = feedKey(feed)
  if (key !== lastKey || now - lastWriteAt >= HEARTBEAT_MS) {
    await writeAtomic($, path('state.json'), JSON.stringify(feed, null, 1))
    lastKey = key
    lastWriteAt = now
  }
  $.ui.status(statusLine(feed))
}

// ---- answers -----------------------------------------------------------------

async function handleActions($: $) {
  let entries: { name: string; kind: string }[] = []
  try { entries = await $.fs.list(path('actions')) } catch { return }
  for (const entry of entries) {
    if (entry.kind !== 'file' || !entry.name.endsWith('.json')) continue
    const src = path('actions', entry.name)
    const taking = `${src}.taking`
    if (!(await move($, src, taking))) continue
    const raw = await readJson(taking, $)
    const verdict = checkAction(raw, feed)
    const fallbackId = entry.name.replace(/\.json$/, '').replace(/[^A-Za-z0-9_-]/g, '').slice(0, 64) || 'unknown'
    const id = verdict.ok ? verdict.action.id : (verdict.id ?? fallbackId)
    let result: { id: string; ok: boolean; status: number | null; error: string | null; at: string }
    if (!verdict.ok) {
      result = { id, ok: false, status: null, error: verdict.error, at: new Date(await $.clock.now()).toISOString() }
    } else {
      const a = verdict.action
      try {
        if (a.kind === 'resolve') {
          // The app's "Resolve": PATCH the thread (root message id) with resolved: true.
          await api($, 'PATCH', `/v1/code/channels/${encodeURIComponent(a.project)}/threads/${encodeURIComponent(a.thread)}`, { resolved: true })
          result = { id, ok: true, status: 200, error: null, at: new Date(await $.clock.now()).toISOString() }
        } else {
          const r = await api($, 'POST', `/v1/code/channels/${encodeURIComponent(a.project)}/decisions/${encodeURIComponent(a.decision)}/choose`, { option_index: a.option })
          result = { id, ok: true, status: 200, error: r?.already_decided === true ? 'already decided' : null, at: new Date(await $.clock.now()).toISOString() }
        }
      } catch (err) {
        const e = err as { status?: number; reason?: string }
        result = { id, ok: false, status: e.status ?? null, error: e.reason || `http ${e.status ?? 'error'}`, at: new Date(await $.clock.now()).toISOString() }
      }
      if (a.kind === 'choose') decisionCache.delete(feed?.threads.find(t => t.decision?.id === a.decision)?.id ?? '')
      projectAt.set(a.project, 0)
      await pollProject($, a.project, await $.clock.now())
    }
    await writeAtomic($, path('results', `${id}.json`), JSON.stringify(result))
    await remove($, taking)
  }
}

/** Logs a failure once per distinct message; never a token or a message body. */
let lastNote = ''
function note($: $, where: string, err: unknown) {
  const e = err as { message?: string; status?: number; reason?: string }
  const what = e?.message ?? (e?.status !== undefined ? `http ${e.status}${e.reason ? ` ${e.reason}` : ''}` : String(err))
  const text = `aideck-projects ${where}: ${what}`.slice(0, 200)
  if (text !== lastNote) { lastNote = text; $.ui.log(text) }
}

// ---- the loop ------------------------------------------------------------------

async function tick($: $) {
  if (busy) return
  busy = true
  try {
    const now = await $.clock.now()
    await electOrRefresh($, now)
    if (!leader) {
      const shown = await readJson(path('state.json'), $)
      if (shown?.v === 2) $.ui.status(statusLine(shown))
      return
    }
    if (now - lastRound >= MIN_ROUND_MS || lastRound === 0) {
      lastRound = now
      await pollChannels($, now)
      const due = projects
        .filter(p => now - (projectAt.get(p.id) ?? 0) >= THREADS_EVERY_MS + backoffMs(projectFails.get(p.id) ?? 0))
        .sort((a, b) => (projectAt.get(a.id) ?? 0) - (projectAt.get(b.id) ?? 0))
        .slice(0, MAX_PROJECT_READS_PER_TICK)
      for (const p of due) await pollProject($, p.id, now)
    }
    if (projects.length || feed) await publish($, now)
    await handleActions($)
  } catch (err) {
    note($, 'tick', err) // a failed tick waits for the next one
  } finally {
    busy = false
  }
}

async function orgId($: $): Promise<string | undefined> {
  const home = (await $.env.get('USERPROFILE')) ?? (await $.env.get('HOME'))
  if (!home) return undefined
  try {
    const id = JSON.parse(await $.fs.read(`${home}${sep}.claude.json`))?.oauthAccount?.organizationUuid
    return typeof id === 'string' && /^[0-9a-f-]{36}$/i.test(id) ? id : undefined
  } catch {
    return undefined
  }
}


export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    try {
      // $.session.machine() is newer than some builds; OS=Windows_NT is set on every Windows
      isWindows = (await $.env.get('OS')) === 'Windows_NT'
      sep = isWindows ? '\\' : '/'
      const base = isWindows ? await $.env.get('LOCALAPPDATA') : `${(await $.env.get('HOME')) ?? ''}/.local/share`
      if (!base) return r
      dir = `${base}${sep}aideck${sep}projects`
      me = await $.session.id()
      nonce = Array.from(crypto.getRandomValues(new Uint8Array(8)), b => b.toString(16).padStart(2, '0')).join('')
      org = await orgId($)
      await $.fs.write(path('actions', '.keep'), '')
      timer?.cancel()
      timer = $.clock.every(TICK_MS, () => tick($))
      void tick($)
    } catch (err) {
      note($, 'start', err)
    }
    return r
  })

  on('session.end', async ($, e, next) => {
    timer?.cancel()
    await release($)
    return next(e)
  })
}
