// fork: Mission Control data model. Mirrors the Claude plugin's GET /claude/feed (plugin src/feed.rs).
// Import-free so it runs under `deno test` without Vite aliases.

export type SessionState = "idle" | "working" | "waiting" | "done";

export interface FeedSession {
	id: string;
	name: string;
	project: string;
	cwd: string;
	state: SessionState;
	activity: string | null;
	prompt: string | null;
	turn_tools: number;
	last_turn_tokens?: number | null;
	state_ms: number;
	age_ms: number;
	quiet_ms: number;
}

export interface FeedPending {
	id: number;
	session_id: string;
	tool: string;
	summary: string;
	detail: string;
	has_suggestions: boolean;
	held_ms: number;
	left_ms: number;
	risk: string;
}

export interface FeedUsage {
	five_hour: number | null;
	week: number | null;
	at_ms: number;
	stale: boolean;
}

export type EventKind = "prompt" | "waiting" | "done" | "ended" | "allowed" | "always" | "denied" | "failed";

export interface FeedEvent {
	t: number;
	session: string;
	name: string;
	kind: EventKind;
	text: string;
}

export interface Feed {
	version: number;
	now_ms: number;
	hooks_installed: boolean;
	deck_answers: boolean;
	sessions: FeedSession[];
	pending: FeedPending[];
	usage: FeedUsage | null;
	events: FeedEvent[];
}

/** After this long away, the window greets you with what happened. */
export const AWAY_MS = 10 * 60 * 1000;
/** Keep this many log entries in the window. */
export const EVENTS_KEPT = 300;

const RANK: Record<SessionState, number> = { waiting: 0, done: 1, working: 2, idle: 3 };

/** Board order: needs you, done, working, idle; longest in that state first. */
export function boardOrder(sessions: FeedSession[]): FeedSession[] {
	return [...sessions].sort((a, b) => RANK[a.state] - RANK[b.state] || b.state_ms - a.state_ms);
}

export function counts(sessions: FeedSession[]): Record<SessionState, number> {
	const c: Record<SessionState, number> = { idle: 0, working: 0, waiting: 0, done: 0 };
	for (const s of sessions) c[s.state]++;
	return c;
}

/** "12s", "4m", "1h 12m", "2d 3h". */
export function duration(ms: number): string {
	const s = Math.max(0, Math.floor(ms / 1000));
	if (s < 60) return `${s}s`;
	const m = Math.floor(s / 60);
	if (m < 60) return `${m}m`;
	const h = Math.floor(m / 60);
	if (h < 24) return m % 60 ? `${h}h ${m % 60}m` : `${h}h`;
	const d = Math.floor(h / 24);
	return h % 24 ? `${d}d ${h % 24}h` : `${d}d`;
}

/** The timer text a card shows for its state. */
export function timerLabel(s: FeedSession): string {
	const t = duration(s.state_ms);
	switch (s.state) {
		case "working":
			return `working ${t}`;
		case "waiting":
			return `waiting ${t}`;
		case "done":
			return `done ${t} ago`;
		default:
			return `idle ${t}`;
	}
}

/** Merge newly polled log entries into what the window already has (no duplicates, capped). */
export function mergeEvents(have: FeedEvent[], fresh: FeedEvent[]): FeedEvent[] {
	if (!fresh.length) return have;
	const key = (e: FeedEvent) => `${e.t}|${e.session}|${e.kind}|${e.text}`;
	const seen = new Set(have.map(key));
	const merged = have.concat(fresh.filter((e) => !seen.has(key(e))));
	merged.sort((a, b) => a.t - b.t);
	return merged.slice(-EVENTS_KEPT);
}

export interface DigestRow {
	session: string;
	name: string;
	/** What it's doing now if still live, else its last logged event. */
	state: SessionState | "ended";
	/** Log entries for this session while you were away. */
	events: number;
	last: FeedEvent;
}

export interface Digest {
	awayMs: number;
	needsYou: number;
	finished: number;
	answered: number;
	prompts: number;
	rows: DigestRow[];
}

/** What happened since `since` (epoch ms), or null if nothing worth a banner. */
export function digest(events: FeedEvent[], sessions: FeedSession[], since: number, now: number): Digest | null {
	const recent = events.filter((e) => e.t > since);
	if (!recent.length) return null;
	const live = new Map(sessions.map((s) => [s.id, s]));
	const bySession = new Map<string, FeedEvent[]>();
	for (const e of recent) bySession.set(e.session, [...(bySession.get(e.session) ?? []), e]);
	const rows: DigestRow[] = [...bySession.entries()].map(([session, list]) => {
		const last = list[list.length - 1];
		const cur = live.get(session);
		return { session, name: cur?.name ?? last.name, state: cur ? cur.state : "ended", events: list.length, last };
	});
	const rank = (r: DigestRow) => (r.state == "ended" ? 4 : RANK[r.state]);
	rows.sort((a, b) => rank(a) - rank(b) || b.last.t - a.last.t);
	return {
		awayMs: now - since,
		needsYou: rows.filter((r) => r.state == "waiting").length,
		finished: recent.filter((e) => e.kind == "done").length,
		answered: recent.filter((e) => e.kind == "allowed" || e.kind == "always" || e.kind == "denied").length,
		prompts: recent.filter((e) => e.kind == "prompt").length,
		rows,
	};
}

/** One line for the activity list. */
export function describeEvent(e: FeedEvent): string {
	switch (e.kind) {
		case "prompt":
			return e.text ? `You: "${e.text}"` : "You sent a prompt";
		case "waiting":
			return e.text ? `Needs you: ${e.text}` : "Needs you";
		case "done":
			return "Finished";
		case "ended":
			return "Session ended";
		case "allowed":
			return `Allowed ${e.text}`;
		case "always":
			return `Always allowed ${e.text}`;
		case "denied":
			return `Denied ${e.text}`;
		case "failed":
			return e.text ? `Failed: ${e.text}` : "Failed";
	}
}

/** "850 tok", "12k tok", "1.2M tok". */
export function tokens(n: number): string {
	return (n >= 1e6 ? (n / 1e6).toFixed(1) + "M" : n >= 1e3 ? Math.round(n / 1e3) + "k" : String(n)) + " tok";
}

/** Bar fill colour for a usage percentage. */
export function usageTone(pct: number | null): "ok" | "warn" | "high" {
	if (pct == null || pct < 60) return "ok";
	return pct < 85 ? "warn" : "high";
}
