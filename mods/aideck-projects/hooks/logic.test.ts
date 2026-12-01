import { expect, test } from 'claude-code/testing'
import { backoffMs, buildFeed, checkAction, mayTakeLock, openDecision, parseLock, statusLine, threadTitle, toProject, toThreads } from './logic'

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
