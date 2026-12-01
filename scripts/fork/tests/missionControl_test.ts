// fork: tests for src/lib/fork/missionControl.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import {
	AWAY_MS,
	boardOrder,
	counts,
	describeEvent,
	digest,
	doing,
	duration,
	EVENTS_KEPT,
	groups,
	OLD_DONE_MS,
	humanText,
	type FeedEvent,
	type FeedSession,
	liveName,
	mergeEvents,
	repeatsTitle,
	shownEvents,
	timerLabel,
	tokens,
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

Deno.test("humanText strips tool envelopes down to what a person typed", () => {
	assert.equal(humanText("fix  the deck"), "fix the deck");
	assert.equal(
		humanText(`<wake reason="mention"><thread><message trigger="true" author="Guy">can you &#34;add&#34; a test?</message></thread><system-note>x</system-note></wake>`),
		'can you "add" a test?',
	);
	assert.equal(humanText(`<coordinator-relay><relay><cited author="user">looks trash</cited><note>fix it</note></relay></coordinator-relay>`), "looks trash");
	assert.equal(humanText("<task-notification> <task-id>by1</task-id></task-notification>"), "");
	assert.equal(humanText(`<wake reason="mention" current-time="2026-12-01T03:04:37Z"> <project id="chan_x" type="project">…`), "", "cut-off envelope");
	assert.equal(humanText(null), "");
	const events = [
		{ t: 1, session: "a", name: "a", kind: "prompt" as const, text: "<task-notification>x</task-notification>" },
		{ t: 2, session: "a", name: "a", kind: "prompt" as const, text: "hi" },
		{ t: 3, session: "a", name: "a", kind: "done" as const, text: "" },
	];
	assert.deepEqual(shownEvents(events).map((e) => e.t), [2, 3]);
});

Deno.test("tokens stay short at any size", () => {
	assert.deepEqual([850, 12_400, 1_234_000, 497_700_000, 3_650_800_000].map(tokens), ["850 tok", "12k tok", "1.2M tok", "498M tok", "3.7B tok"]);
});

Deno.test("board groups: needs you, working, recent done; old done and idle fold", () => {
	const g = groups([
		s("w", "working", 5),
		s("old", "done", OLD_DONE_MS + 1),
		s("new", "done", 60_000),
		s("newer", "done", 1_000),
		s("ask", "waiting", 3),
		s("idle", "idle", 10),
	]);
	assert.deepEqual(g.needsYou.map((x) => x.id), ["ask"]);
	assert.deepEqual(g.working.map((x) => x.id), ["w"]);
	assert.deepEqual(g.done.map((x) => x.id), ["newer", "new"]);
	assert.deepEqual(g.earlier.map((x) => x.id), ["old", "idle"]);
	assert.equal(doing("Bash npm test"), "Running npm test");
	assert.equal(doing("Edit audio.rs"), "Editing audio.rs");
	assert.equal(doing("Thinking"), "Thinking");
	assert.equal(doing(null), "Working");
	assert.equal(humanText('<project_claude_message session="session_01HX6DZRcgKMYqcPpbxZQ6x'), "", "cut-off tag");
});

Deno.test("cards don't repeat the title; activity uses the live name", () => {
	assert.ok(repeatsTitle("fix the deck dropout", "fix the deck dropout"));
	assert.ok(repeatsTitle("Read-only check, do NOT restart anything: which exe", "Read-only check, do NOT restart anyth…"));
	assert.ok(!repeatsTitle("now add a test", "fix the deck dropout"));
	const e = { t: 1, session: "a", name: "aideck", kind: "done" as const, text: "" };
	assert.equal(liveName(e, [s("a", "done")]), "a");
	assert.equal(liveName(e, []), "aideck", "ended sessions keep their logged name");
});
