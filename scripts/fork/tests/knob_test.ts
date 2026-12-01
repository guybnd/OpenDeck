// fork: tests for src/lib/fork/knob.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { isKnob, isParent, KNOB_SLOTS, KNOB_UUID, slotChild } from "../../../src/lib/fork/knob.ts";

// deno-lint-ignore no-explicit-any
const inst = (uuid: string, extra: any = {}): any => ({ action: { uuid }, context: uuid, states: [], current_state: 0, settings: {}, children: null, ...extra });

const knob = inst(KNOB_UUID, {
	settings: { slots: ["cw", "press"] },
	children: [inst("a.next"), inst("a.open")],
});

Deno.test("slot order is left, press, right", () => {
	assert.deepEqual(KNOB_SLOTS.map((s) => s.id), ["ccw", "press", "cw"]);
});

Deno.test("slotChild finds children by settings.slots", () => {
	assert.equal(slotChild(knob, "cw")?.action.uuid, "a.next");
	assert.equal(slotChild(knob, "press")?.action.uuid, "a.open");
	assert.equal(slotChild(knob, "ccw"), null);
});

Deno.test("slotChild is safe on non-knobs and bad settings", () => {
	assert.equal(slotChild(null, "cw"), null);
	assert.equal(slotChild(inst("a.vol"), "cw"), null);
	assert.equal(slotChild({ ...knob, settings: null }, "cw"), null);
	assert.equal(slotChild({ ...knob, settings: { slots: ["cw", "press", "ccw"] } }, "ccw"), null);
});

Deno.test("parents are not allowed in slots", () => {
	assert.ok(isParent("opendeck.multiaction"));
	assert.ok(isParent("opendeck.toggleaction"));
	assert.ok(isParent(KNOB_UUID));
	assert.ok(!isParent("com.guybnd.aideck.claude.allow"));
	assert.ok(isKnob(knob));
	assert.ok(!isKnob(null));
});

Deno.test("describeControl: slots, whole-knob hints, plain names", async () => {
	const { describeControl } = await import("../../../src/lib/fork/knob.ts");
	// deno-lint-ignore no-explicit-any
	const named = (uuid: string, name: string, extra: any = {}): any => inst(uuid, { action: { uuid, name }, ...extra });
	const k = named(KNOB_UUID, "Knob", {
		settings: { slots: ["cw", "ccw"] },
		children: [named("a.vol", "Volume up"), named("a.vol2", "Volume down")],
	});
	assert.deepEqual(describeControl(k), ["↺ Volume down", "↻ Volume up"]);
	assert.deepEqual(describeControl(named("com.guybnd.aideck.claude.steer", "Projects / Back")), ["Projects / Back", "↻ projects", "● back"]);
	assert.deepEqual(describeControl(named("x.y", "Home")), ["Home"]);
	assert.deepEqual(describeControl(null), []);
	assert.deepEqual(describeControl(named("com.guybnd.aideck.whisper.ptt", "Push to Talk", { settings: { target: "focused" } })), ["Push to Talk", "→ where you're typing"]);
	assert.deepEqual(describeControl(named("com.guybnd.aideck.whisper.ptt", "Push to Talk", { settings: {} })), ["Push to Talk", "→ selected session"]);
});
