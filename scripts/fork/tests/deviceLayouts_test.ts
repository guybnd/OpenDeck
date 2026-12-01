// fork: tests for src/lib/fork/deviceLayouts.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { findLayout, slotContext, type LayoutDevice } from "../../../src/lib/fork/deviceLayouts.ts";

const n3: LayoutDevice = { id: "n3-ABC123", name: "Mirabox N3 (6603:1003)", rows: 3, columns: 3, encoders: 3 };

Deno.test("N3 gets the hardware layout", () => {
	const layout = findLayout(n3);
	assert.ok(layout);
	assert.equal(layout.id, "mirabox-n3");
	assert.equal(layout.items.length, 12);
});

Deno.test("N3 keeps upstream slot indices", () => {
	const items = findLayout(n3)!.items;
	const keys = items.filter((i) => i.controller == "Keypad").map((i) => i.position);
	const encoders = items.filter((i) => i.controller == "Encoder").map((i) => i.position);
	assert.deepEqual(keys, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
	assert.deepEqual(encoders, [0, 1, 2]);
	for (const i of items) {
		if (i.controller == "Keypad") assert.equal(i.position, i.navRow * 3 + i.navCol);
		else assert.deepEqual([i.navRow, i.navCol], [3, i.position]);
	}
});

Deno.test("N3 shapes: 2 LCD rows, 1 button row, big middle knob above two small ones", () => {
	const items = findLayout(n3)!.items;
	const keys = items.filter((i) => i.controller == "Keypad");
	assert.deepEqual(keys.map((k) => k.shape), ["lcd", "lcd", "lcd", "lcd", "lcd", "lcd", "button", "button", "button"]);
	assert.ok(keys[6].size < keys[0].size);
	const [left, big, right] = items.filter((i) => i.controller == "Encoder");
	assert.ok(big.size > left.size && big.size > right.size);
	assert.ok(big.y < left.y && big.y < right.y);
	assert.ok(left.x < big.x && big.x < right.x);
	assert.equal(left.y, right.y);
});

Deno.test("N3 items stay inside the layout and don't overlap", () => {
	const layout = findLayout(n3)!;
	for (const i of layout.items) {
		assert.ok(i.x - i.size / 2 >= 0 && i.x + i.size / 2 <= layout.width, `x out of bounds: ${i.controller} ${i.position}`);
		assert.ok(i.y - i.size / 2 >= 0 && i.y + i.size / 2 <= layout.height, `y out of bounds: ${i.controller} ${i.position}`);
	}
	for (const a of layout.items) {
		for (const b of layout.items) {
			if (a === b) continue;
			const dist = Math.hypot(a.x - b.x, a.y - b.y);
			// Square keys: compare half-diagonals is too strict; half-sides along the separating axis is enough here.
			const apart = Math.abs(a.x - b.x) >= (a.size + b.size) / 2 || Math.abs(a.y - b.y) >= (a.size + b.size) / 2 || dist >= (a.size + b.size) / 2 * Math.SQRT2;
			assert.ok(apart, `overlap: ${a.controller} ${a.position} / ${b.controller} ${b.position}`);
		}
	}
});

Deno.test("other devices fall back to the upstream grid", () => {
	assert.equal(findLayout({ id: "sd-XYZ", name: "Stream Deck", rows: 3, columns: 5, encoders: 0 }), null);
	assert.equal(findLayout({ ...n3, id: "sd-ABC" }), null);
	assert.equal(findLayout({ ...n3, encoders: 0 }), null);
});

Deno.test("slot context carries the page it is on", () => {
	const item = findLayout(n3)!.items.find((i) => i.controller == "Keypad" && i.position == 3)!;
	assert.deepEqual(slotContext("n3-ABC123", "page 2", item), { device: "n3-ABC123", profile: "page 2", controller: "Keypad", position: 3 });
});
