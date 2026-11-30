// fork: tests for src/lib/fork/recipes.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { available, placements, RECIPES } from "../../../src/lib/fork/recipes.ts";

const byId = (id: string) => RECIPES.find((r) => r.id == id)!;

Deno.test("keypad recipes fill the drop key's row on the N3 (3x3 keys, 3 knobs)", () => {
	const p = placements(byId("approval"), 4, 3, 9, 3);
	assert.deepEqual(
		p.map((x) => [x.controller, x.position]),
		[
			["Keypad", 3],
			["Keypad", 4],
			["Keypad", 5],
		],
	);
	assert.equal(p[0].slot.uuid, "com.guybnd.aideck.claude.allow");
	const talk = placements(byId("talk"), 8, 3, 9, 3);
	assert.deepEqual(
		talk.map((x) => x.position),
		[6, 7, 8],
	);
	assert.deepEqual(talk[0].slot.settings, { target: "focused" });
});

Deno.test("knob recipes fill the knobs; small decks drop what doesn't fit", () => {
	assert.deepEqual(
		placements(byId("knobs"), 2, 3, 9, 3).map((x) => [x.controller, x.position]),
		[
			["Encoder", 0],
			["Encoder", 1],
			["Encoder", 2],
		],
	);
	assert.equal(placements(byId("knobs"), 0, 3, 9, 1).length, 1);
	assert.equal(placements(byId("approval"), 0, 2, 4, 0).length, 2, "2-column deck");
	assert.equal(placements(byId("approval"), 3, 2, 3, 0).length, 1, "last row cut at the key count");
});

Deno.test("recipes need all their actions installed", () => {
	const claudeOnly = new Set(RECIPES.flatMap((r) => r.slots.map((s) => s.uuid)).filter((u) => !u.includes(".whisper.")));
	const ids = available(RECIPES, claudeOnly).map((r) => r.id);
	assert.ok(!ids.includes("talk"));
	assert.ok(ids.includes("approval"));
	for (const r of RECIPES) assert.ok(r.slots.length > 0 && r.name && r.description);
});
