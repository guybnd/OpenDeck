// fork: Mission Control's live feed. Polls the Claude plugin (through the app backend, src-tauri/src/fork/feed.rs)
// once a second while the window is on screen. Later features (tray panel, approval popup) reuse this store.
import type { Feed, FeedEvent } from "./missionControl.ts";

import { mergeEvents } from "./missionControl.ts";

import { invoke } from "@tauri-apps/api/core";
import { writable } from "svelte/store";

export type FeedStatus = "loading" | "ok" | "offline" | "old";

export interface FeedState {
	status: FeedStatus;
	feed: Feed | null;
	events: FeedEvent[];
	/** Local clock minus the plugin's clock, to place log times. */
	skew: number;
	error: string | null;
}

export const feedState = writable<FeedState>({ status: "loading", feed: null, events: [], skew: 0, error: null });

/** Live usage from local Claude Code logs (Claude plugin's /claude/usage); null until it answers. */
export interface LiveUsage {
	generatedMs: number;
	block: null | { startMs: number; endMs: number; totalTokens: number; costUsd: number; burnUsdPerHour: number };
	today: { totalTokens: number; costUsd: number; requests: number };
	week: { totalTokens: number; costUsd: number; requests: number };
	plan: null | { fiveHourPct: number | null; weekPct: number | null; atMs: number; stale: boolean };
}

export const liveUsage = writable<LiveUsage | null>(null);

const USAGE_EVERY = 15;
let ticks = 0;

async function pollUsage(): Promise<void> {
	try {
		liveUsage.set(await invoke<LiveUsage>("fork_usage"));
	} catch {
		liveUsage.set(null);
	}
}

const POLL_MS = 1000;
let timer: ReturnType<typeof setInterval> | null = null;
let users = 0;
let lastT = 0;
let busy = false;

let boardShown = true;

/** Mission Control (or a later view that can answer prompts) is the tab on screen. */
export function setBoardShown(shown: boolean): void {
	boardShown = shown;
}

/** The board is on screen and the window focused: the plugin may hold permission prompts for it. */
export function watching(): boolean {
	return boardShown && !document.hidden && document.hasFocus();
}

export async function poll(): Promise<void> {
	if (busy) return;
	busy = true;
	try {
		const feed = await invoke<Feed>("fork_feed", { since: lastT, watch: watching() });
		feedState.update((s) => {
			const events = mergeEvents(s.events, feed.events ?? []);
			lastT = events.length ? events[events.length - 1].t : lastT;
			return { status: "ok", feed, events, skew: Date.now() - feed.now_ms, error: null };
		});
	} catch (error) {
		const text = String(error);
		feedState.update((s) => ({ ...s, status: text.includes("404") ? "old" : "offline", error: text }));
	} finally {
		busy = false;
	}
}

/** Start polling (reference counted: every view that shows the feed calls this and the returned stop). */
export function startFeed(): () => void {
	users++;
	if (!timer) {
		poll();
		pollUsage();
		timer = setInterval(() => {
			if (document.hidden) return;
			poll();
			if (++ticks % USAGE_EVERY == 0) pollUsage();
		}, POLL_MS);
	}
	return () => {
		users--;
		if (users <= 0 && timer) {
			clearInterval(timer);
			timer = null;
			users = 0;
		}
	};
}

export type Act = { action: "allow" | "always" | "deny"; id: number } | { action: "open" | "seen"; session: string } | { action: "install_hooks" };

/** Send an action to the plugin, then refresh. Returns false if it was refused or gone. */
export async function act(action: Act): Promise<boolean> {
	try {
		const reply = await invoke<{ ok: boolean }>("fork_feed_act", { action });
		return reply.ok;
	} catch (error) {
		console.warn("fork_feed_act", error);
		return false;
	} finally {
		poll();
	}
}

/** Start a new Claude Code session in the desktop app. */
export function newSession(folder?: string): Promise<void> {
	const url = folder ? `claude://code/new?folder=${encodeURIComponent(folder)}` : "claude://code/new";
	return invoke("open_url", { url });
}
