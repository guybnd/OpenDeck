import { expect, test } from 'claude-code/testing'
import { backoffMs, baseName, buildFeed, checkAction, checkPost, extOf, grantFrom, mayTakeLock, messageBody, multipart, openDecision, parseLock, pngSize, POST_MAX_TEXT_BYTES, statusLine, threadTitle, toProject, toThreads, uploadError, uuid } from './logic'

const CHAN = 'chan_01Test'
const ROOT = 'cmsg_01Root'
const CARD = 'cmsg_01Card'

const ask = (id: string, at: string, recommended = 1) => ({
  id, created_at: at, server_notice: true,
  body: JSON.stringify({ kind: 'activity', tool: 'ask_decision', text: 'x', decision: { version: 1, question: 'Ship it?', options: [{ label: 'No' }, { label: 'Yes' }], recommended } }),
})
const decide = (decision: string, at: string) => ({
  id: `cmsg_n${at}`, created_at: at, server_notice: true,
  body: JSON.stringify({ kind: 'activity', tool: 'decide', decision_id: decision, option_index: 1 }),
})

test('project rows map and archived ones drop', () => {
  expect(toProject({ id: CHAN, name: 'AI Dock', has_unread: true, device_protected: false })).toEqual({ id: CHAN, name: 'AI Dock', unread: true, deviceProtected: false })
  expect(toProject({ id: CHAN, archived_at: '2026-01-01' })).toBe(null)
  expect(toProject({ id: 'nope' })).toBe(null)
})

test('title prefers a rename, then the bound session, then the preview', () => {
  expect(threadTitle({ display_name: 'Renamed', bound_sessions: [{ title: 'S' }] })).toBe('Renamed')
  expect(threadTitle({ bound_sessions: [{ title: 'Make keys readable' }], thread_preview: 'p' })).toBe('Make keys readable')
  expect(threadTitle({ thread_preview: 'run tests' })).toBe('run tests')
  expect(threadTitle({})).toBe('Untitled thread')
})

test('thread list skips resolved and archived, attaches decisions to needs_input only', () => {
  const list = {
    sections: [
      { status: 'needs_input', data: [{ id: ROOT, thread_root_id: ROOT, thread_status: 'needs_input', has_unread: true, last_reply_at: '2026-12-01T10:00:00Z', thread_preview: 'waiting', bound_sessions: [{ title: 'Deck keys' }] }] },
      { status: 'working', data: [{ id: 'cmsg_02', thread_status: 'working', thread_any_session_working: true, unread_count: '3' }] },
      { status: 'resolved', data: [{ id: 'cmsg_03', thread_status: 'resolved' }] },
      { status: 'archived', data: [{ id: 'cmsg_04' }] },
    ],
  }
  const d = { id: CARD, question: 'Ship it?', options: ['No', 'Yes'], recommended: 1 }
  const out = toThreads(CHAN, list, new Map([[ROOT, d], ['cmsg_02', d]]))
  expect(out.map(t => t.id)).toEqual([ROOT, 'cmsg_02'])
  expect(out[0]).toEqual({ id: ROOT, project: CHAN, title: 'Deck keys', status: 'needs_input', working: false, unread: 1, lastActivity: '2026-12-01T10:00:00Z', preview: 'waiting', decision: d })
  expect(out[1].decision).toBe(null)
  expect(out[1].unread).toBe(3)
  expect(out[1].working).toBe(true)
})

test('open decision is the newest card no decide notice closed', () => {
  expect(openDecision([ask(CARD, '2026-12-01T10:00:00Z')])).toEqual({ id: CARD, question: 'Ship it?', options: ['No', 'Yes'], recommended: 1 })
  expect(openDecision([ask(CARD, '2026-12-01T10:00:00Z'), decide(CARD, '2026-12-01T10:01:00Z')])).toBe(null)
  const newer = ask('cmsg_01Newer', '2026-12-01T11:00:00Z', 9)
  expect(openDecision([newer, ask(CARD, '2026-12-01T10:00:00Z')])?.id).toBe('cmsg_01Newer')
  expect(openDecision([newer])?.recommended).toBe(null)
  expect(openDecision([{ id: 'x', body: 'plain text' }])).toBe(null)
})

test('actions are checked against the feed', () => {
  const feed = buildFeed(0, [], toThreads(CHAN, { sections: [{ status: 'needs_input', data: [{ id: ROOT }] }] }, new Map([[ROOT, { id: CARD, question: 'q', options: ['a', 'b'], recommended: null }]])))
  const good = { v: 1, id: 'a1', kind: 'choose', project: CHAN, decision: CARD, option: 1 }
  expect(checkAction(good, feed)).toEqual({ ok: true, action: good })
  expect(checkAction({ ...good, option: 2 }, feed)).toEqual({ ok: false, id: 'a1', error: 'option out of range' })
  expect(checkAction({ ...good, decision: 'cmsg_other' }, feed)).toEqual({ ok: false, id: 'a1', error: 'decision not open' })
  expect(checkAction({ ...good, kind: 'open_thread' }, feed)).toEqual({ ok: false, id: 'a1', error: 'unknown kind' })
  expect(checkAction({ ...good, id: '../x' }, feed)).toEqual({ ok: false, id: null, error: 'bad id' })
  expect(checkAction(good, null)).toEqual({ ok: false, id: 'a1', error: 'no feed yet' })
})

test('resolve actions name a thread and need no feed', () => {
  const resolve = { v: 1, id: 'r1', kind: 'resolve', project: CHAN, thread: ROOT }
  expect(checkAction(resolve, null)).toEqual({ ok: true, action: resolve })
  expect(checkAction({ ...resolve, thread: '../x' }, null)).toEqual({ ok: false, id: 'r1', error: 'bad thread' })
  expect(checkAction({ ...resolve, project: 'x' }, null)).toEqual({ ok: false, id: 'r1', error: 'bad project' })
})

test('feed sorts by urgency and the status line counts', () => {
  const feed = buildFeed(Date.parse('2026-12-01T00:00:00Z'), [{ id: CHAN, name: 'A', unread: false, deviceProtected: false }], toThreads(CHAN, {
    sections: [
      { status: 'idle', data: [{ id: 'cmsg_i' }] },
      { status: 'needs_input', data: [{ id: 'cmsg_n' }] },
      { status: 'failed', data: [{ id: 'cmsg_f' }] },
    ],
  }, new Map()))
  expect(feed.v).toBe(2)
  expect(feed.updatedAt).toBe('2026-12-01T00:00:00.000Z')
  expect(feed.threads.map(t => t.status)).toEqual(['needs_input', 'failed', 'idle'])
  expect(statusLine(feed)).toBe('aideck: 1 project, 2 need you')
})

test('lock: free, stale, own or released may be taken', () => {
  expect(mayTakeLock(null, 'me', 100)).toBe(true)
  expect(mayTakeLock({ session: 'other', at: 100, nonce: 'n' }, 'me', 20_000)).toBe(false)
  expect(mayTakeLock({ session: 'other', at: 100, nonce: 'n' }, 'me', 40_000)).toBe(true)
  expect(mayTakeLock({ session: '', at: 0, nonce: '' }, 'me', 1)).toBe(true)
  expect(mayTakeLock({ session: 'me', at: 100, nonce: 'n' }, 'me', 200)).toBe(true)
  expect(parseLock('{bad')).toBe(null)
  expect(backoffMs(0)).toBe(0)
  expect(backoffMs(1)).toBe(10_000)
  expect(backoffMs(20)).toBe(300_000)
})

// ---- posts -------------------------------------------------------------------


const post = { v: 1, id: 'p1', kind: 'post', project: CHAN, thread: ROOT, text: ' hub test: ignore ' }

test('post requests are checked', () => {
  expect(checkPost(post)).toEqual({ ok: true, post: { v: 1, id: 'p1', kind: 'post', project: CHAN, thread: ROOT, text: 'hub test: ignore', image: null } })
  expect(checkPost({ ...post, kind: 'choose' })).toEqual({ ok: false, id: 'p1', error: 'unknown kind' })
  expect(checkPost({ ...post, thread: 'cmsg_../x' })).toEqual({ ok: false, id: 'p1', error: 'bad thread' })
  expect(checkPost({ ...post, project: 'chan_a/b' })).toEqual({ ok: false, id: 'p1', error: 'bad project' })
  expect(checkPost({ ...post, text: '  ' })).toEqual({ ok: false, id: 'p1', error: 'empty text' })
  expect(checkPost({ ...post, text: 'é'.repeat(POST_MAX_TEXT_BYTES / 2 + 1) })).toEqual({ ok: false, id: 'p1', error: 'text too long' })
  expect(checkPost({ ...post, image: { path: 'C:\\a.bmp', mime: 'image/bmp' } })).toEqual({ ok: false, id: 'p1', error: 'image type not supported' })
  const withImage = checkPost({ ...post, image: { path: 'C:\\n\\a.png', mime: 'image/png', width: 64, height: -1 } })
  expect(withImage.ok && withImage.post.image).toEqual({ path: 'C:\\n\\a.png', mime: 'image/png', width: 64, height: null })
})

test('message body replies in the thread and carries the staged image', () => {
  const p = checkPost(post)
  if (!p.ok) throw new Error('bad')
  expect(messageBody(p.post, 'c1', null)).toEqual({ body: 'hub test: ignore', reply_to_message_id: ROOT, client_message_id: 'c1' })
  expect(messageBody(p.post, 'c1', { path: '/up/a.png', filename: 'a.png', mime: 'image/png', width: 64, height: 64 }).attachments)
    .toEqual([{ staged_upload_path: '/up/a.png', filename: 'a.png', mime_type: 'image/png', image_width: 64, image_height: 64 }])
  expect(messageBody(p.post, 'c1', { path: '/up/a.jpg', filename: 'a.jpg', mime: 'image/jpeg', width: null, height: null }).attachments)
    .toEqual([{ staged_upload_path: '/up/a.jpg', filename: 'a.jpg', mime_type: 'image/jpeg' }])
})

test('upload grant is read like the app reads it', () => {
  expect(grantFrom({ filesystem_id: 'fs1', filestore_jwt: 'j', upload_path: '/u/1', max_bytes: '1000' })).toEqual({ filesystemId: 'fs1', jwt: 'j', path: '/u/1', maxBytes: 1000 })
  expect(grantFrom({ filesystem_id: 'fs1', filestore_jwt: 'j', upload_path: '/u/1', upload_paths: ['bad', '/u/2'] })?.path).toBe('/u/2')
  expect(grantFrom({ filesystem_id: 'fs1', filestore_jwt: 'j', upload_path: 'relative' })).toBe(null)
  expect(grantFrom({ filestore_jwt: 'j', upload_path: '/u/1' })).toBe(null)
})

test('multipart has the params part, then the file bytes', () => {
  const body = multipart('B', { filesystem_id: 'fs1' }, new Uint8Array([1, 2, 3]), 'a"b.png', 'image/png')
  const text = new TextDecoder().decode(body)
  expect(text.startsWith('--B\r\nContent-Disposition: form-data; name="params"\r\nContent-Type: application/json\r\n\r\n{"filesystem_id":"fs1"}\r\n')).toBe(true)
  expect(text.includes('name="file"; filename="a_b.png"\r\nContent-Type: image/png\r\n\r\n\u0001\u0002\u0003\r\n--B--\r\n')).toBe(true)
})

test('upload errors map like the app', () => {
  expect(uploadError(413, '')).toBe('too_large')
  expect(uploadError(429, '')).toBe('rate_limited')
  expect(uploadError(403, '')).toBe('credential')
  expect(uploadError(400, 'exceeded maximum filesystem size limit')).toBe('storage_full')
  expect(uploadError(400, 'nope')).toBe('http 400')
})

test('png size, uuid and file names', () => {
  const ihdr = [137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 64, 0, 0, 1, 0]
  expect(pngSize(new Uint8Array(ihdr))).toEqual({ width: 64, height: 256 })
  expect(pngSize(new Uint8Array([1, 2, 3]))).toBe(null)
  expect(uuid(new Uint8Array(16))).toBe('00000000-0000-4000-8000-000000000000')
  expect(baseName('C:\\notes\\pic.png')).toBe('pic.png')
  expect(extOf('Pic.PNG')).toBe('.png')
  expect(extOf('noext')).toBe('')
})
