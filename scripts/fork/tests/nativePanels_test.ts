// fork: tests for src/lib/fork/nativePanels.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { launchSettings, modelStatus, panelFor, pttSettings, sendTextSettings } from "../../../src/lib/fork/nativePanels.ts";

Deno.test("our actions get native panels, others keep their inspector", () => {
	assert.equal(panelFor("com.guybnd.aideck.claude.launch"), "launch");
	assert.equal(panelFor("com.guybnd.aideck.claude.sendtext"), "sendtext");
	assert.equal(panelFor("com.guybnd.aideck.claude.session"), "session");
	assert.equal(panelFor("com.guybnd.aideck.whisper.ptt"), "ptt");
	assert.equal(panelFor("com.guybnd.aideck.claude.allow"), "info");
	assert.equal(panelFor("com.amansprojects.starterpack.runcommand"), null);
});

Deno.test("settings defaults match the HTML inspectors", () => {
	assert.deepEqual(launchSettings({}), { folder: "", prompt: "", send: false });
	assert.deepEqual(sendTextSettings(null), { text: "", enter: true });
	assert.equal(sendTextSettings({ enter: false }).enter, false);
	const p = pttSettings({ target: "focused" });
	assert.equal(p.target, "focused");
	assert.equal(p.keep_mic, true);
	assert.equal(pttSettings({ keep_mic: false, target: "x" }).keep_mic, false);
	assert.equal(pttSettings({ target: "x" }).target, "auto");
	assert.equal(p.idle_unload, 10);
	assert.equal(pttSettings({ idle_unload: 0 }).idle_unload, 0);
	assert.equal(pttSettings({ idle_unload: 7 }).idle_unload, 10);
});

Deno.test("model status lines", () => {
	assert.equal(modelStatus(undefined).text, "Connecting…");
	const m = { id: "small.en", label: "Small", mb: 466, present: false };
	assert.equal(modelStatus({ ...m, present: true }).tone, "ok");
	assert.equal(modelStatus({ ...m, download: { running: true, done: 50, total: 200 } }).text, "Downloading… 25%");
	assert.equal(modelStatus({ ...m, download: { running: false, done: 0, total: 0, error: "hash mismatch" } }).tone, "err");
	assert.equal(modelStatus(m).text, "Model not downloaded yet (466 MB, one time).");
});
