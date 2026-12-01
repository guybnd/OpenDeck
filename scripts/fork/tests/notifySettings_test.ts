// fork: tests for src/lib/fork/notifySettings.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { defaults, normalize, projectMuted, summary, toggleProject } from "../../../src/lib/fork/notifySettings.ts";

Deno.test("defaults: only what needs you, flash, soft tick", () => {
	const d = defaults();
	assert.equal(d.style, "flash");
	assert.equal(d.sound, "tick");
	assert.equal(d.volume, 40);
	assert.deepEqual(d.events.session_waiting, { show: true, sound: true });
	assert.deepEqual(d.events.project_other, { show: false, sound: false });
	assert.equal(summary(d), "2 events · flash the key · Soft tick at 40%");
});

Deno.test("normalize fills gaps and clamps", () => {
	const s = normalize({ volume: 400, sound: "loud", style: "badge", events: { session_done: { show: true } }, duration_secs: -3 });
	assert.equal(s.volume, 100);
	assert.equal(s.sound, "tick");
	assert.equal(s.style, "badge");
	assert.deepEqual(s.events.session_done, { show: true, sound: false });
	assert.deepEqual(s.events.session_waiting, { show: true, sound: true });
	assert.equal(s.duration_secs, 30);
	assert.deepEqual(normalize(null), defaults());
	assert.deepEqual(normalize({ duration_secs: 0 }).duration_secs, 0);
});

Deno.test("per-project mute toggles case-insensitively", () => {
	let s = toggleProject(defaults(), " Woke ");
	assert.deepEqual(s.muted_projects, ["Woke"]);
	assert.ok(projectMuted(s, "woke"));
	s = toggleProject(s, "WOKE");
	assert.deepEqual(s.muted_projects, []);
	assert.equal(toggleProject(s, "  "), s);
});

Deno.test("summary reflects mode and sound", () => {
	const d = defaults();
	assert.equal(summary({ ...d, mode: "muted" }), "Muted: nothing notifies.");
	assert.equal(summary({ ...d, sound: "off" }), "2 events · flash the key · silent");
	const quiet = { ...d, events: { ...d.events, session_waiting: { show: false, sound: false }, project_needs_you: { show: false, sound: false } } };
	assert.equal(summary(quiet), "Nothing is set to notify.");
	const done = { ...d, mode: "needs_you" as const, events: { ...d.events, session_done: { show: true, sound: true } } };
	assert.match(summary(done), /^2 events/);
});
