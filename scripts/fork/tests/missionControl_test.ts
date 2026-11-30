// fork: tests for src/lib/fork/missionControl.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import {
	AWAY_MS,
	boardOrder,
	counts,
	describeEvent,
	digest,
	duration,
	EVENTS_KEPT,
	type FeedEvent,
	type FeedSession,
	mergeEvents,
	timerLabel,
	usageTone,
} from "../../../src/lib/fork/missionControl.ts";

const s = (id: string, state: FeedSession["state"], state_ms = 0): FeedSession => ({
	id,
	name: id,
	project: "aideck",
	cwd: "E:\\Git\\aideck",
	state,
	activity: null,
	prompt: null,
	turn_tools: 0,
	state_ms,
	age_ms: state_ms,
	quiet_ms: 0,
});

const ev = (t: number, session: string, kind: FeedEvent["kind"], text = ""): FeedEvent => ({ t, session, name: session, kind, text });

Deno.test("board puts needs-you first, longest waiting first", () => {
	const order = boardOrder([s("idle", "idle"), s("w1", "waiting", 10), s("busy", "working"), s("w2", "waiting", 50), s("done", "done")]);
	assert.deepEqual(
		order.map((x) => x.id),
		["w2", "w1", "done", "busy", "idle"],
	);
	assert.deepEqual(counts(order), { idle: 1, working: 1, waiting: 2, done: 1 });
});

Deno.test("durations and timers", () => {
	assert.equal(duration(-5), "0s");
	assert.equal(duration(12_000), "12s");
	assert.equal(duration(4 * 60_000 + 5_000), "4m");
	assert.equal(duration(60 * 60_000), "1h");
	assert.equal(duration(72 * 60_000), "1h 12m");
	assert.equal(duration(51 * 3600_000), "2d 3h");
	assert.equal(timerLabel(s("a", "working", 4 * 60_000)), "working 4m");
	assert.equal(timerLabel(s("a", "done", 9 * 60_000)), "done 9m ago");
	assert.equal(timerLabel(s("a", "waiting", 30_000)), "waiting 30s");
});

Deno.test("events merge without duplicates and stay capped", () => {
	const a = [ev(1, "x", "prompt", "hi"), ev(2, "x", "done")];
	const merged = mergeEvents(a, [ev(2, "x", "done"), ev(3, "y", "waiting")]);
	assert.deepEqual(
		merged.map((e) => e.t),
		[1, 2, 3],
	);
	assert.equal(mergeEvents(a, []), a);
	const many = Array.from({ length: EVENTS_KEPT + 20 }, (_, i) => ev(i, "x", "prompt", String(i)));
	assert.equal(mergeEvents([], many).length, EVENTS_KEPT);
});

Deno.test("welcome-back digest", () => {
	const since = 1_000;
	const now = since + AWAY_MS + 1;
	const events = [
		ev(500, "old", "done"),
		ev(2_000, "a", "prompt", "run tests"),
		ev(3_000, "a", "done"),
		ev(4_000, "b", "waiting", "Bash rm"),
		ev(5_000, "c", "allowed", "git status"),
		ev(6_000, "gone", "ended"),
	];
	const d = digest(events, [s("a", "done"), s("b", "waiting"), s("c", "working")], since, now)!;
	assert.equal(d.awayMs, AWAY_MS + 1);
	assert.equal(d.needsYou, 1);
	assert.equal(d.finished, 1);
	assert.equal(d.answered, 1);
	assert.equal(d.prompts, 1);
	assert.deepEqual(
		d.rows.map((r) => [r.session, r.state]),
		[
			["b", "waiting"],
			["a", "done"],
			["c", "working"],
			["gone", "ended"],
		],
	);
	assert.equal(d.rows[1].events, 2);
	assert.equal(digest(events, [], 10_000, now), null);
});

Deno.test("event lines and usage tones", () => {
	assert.equal(describeEvent(ev(1, "a", "prompt", "fix it")), 'You: "fix it"');
	assert.equal(describeEvent(ev(1, "a", "always", "Bash git")), "Always allowed Bash git");
	assert.equal(describeEvent(ev(1, "a", "waiting")), "Needs you");
	assert.equal(usageTone(null), "ok");
	assert.equal(usageTone(41), "ok");
	assert.equal(usageTone(68), "warn");
	assert.equal(usageTone(90), "high");
});
