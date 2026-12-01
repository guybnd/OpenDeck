// fork: tests for src/lib/fork/layoutShare.ts. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { clashes, describeShape, displayName, type LayoutPreview, previewWarnings } from "../../../src/lib/fork/layoutShare.ts";

const n3 = { name: "N3", rows: 3, columns: 3, encoders: 3, touchpoints: 0, infobars: 0 };
const xl = { name: "XL", rows: 4, columns: 8, encoders: 0, touchpoints: 0, infobars: 0 };

const preview = (extra: Partial<LayoutPreview> = {}): LayoutPreview => ({
	path: "x.aidock",
	exported: "2026-11-30T12:00:00Z",
	app_version: "2.14.3-aidock.1",
	source_device: n3,
	same_controls: true,
	selected_profile: "AI Dock",
	profiles: [
		{ id: "AI Dock", exists: true, keep_both_id: "AI Dock imported" },
		{ id: "Work/Deep", exists: false, keep_both_id: "Work/Deep" },
	],
	missing_plugins: [],
	skipped: [],
	...extra,
});

Deno.test("shape reads like the hardware", () => {
	assert.equal(describeShape(n3), "3×3 keys, 3 knobs");
	assert.equal(describeShape(xl), "8×4 keys");
	assert.equal(describeShape({ ...n3, encoders: 1 }), "3×3 keys, 1 knob");
});

Deno.test("a clean import has no warnings", () => {
	assert.deepEqual(previewWarnings(preview(), n3), []);
});

Deno.test("different deck, missing plugins and skipped entries are explained", () => {
	const w = previewWarnings(
		preview({
			same_controls: false,
			missing_plugins: [{ id: "com.x.vol", name: "Volume Mixer", actions: ["Volume", "Mute"] }, { id: "com.y", name: "com.y", actions: [] }],
			skipped: ["a", "b"],
		}),
		xl,
	);
	assert.equal(w.length, 4);
	assert.match(w[0], /3×3 keys, 3 knobs; this one has 8×4 keys/);
	assert.match(w[1], /Volume Mixer \(Volume, Mute\)/);
	assert.match(w[2], /Plugin not installed: com\.y\. /);
	assert.match(w[3], /2 entries/);
});

Deno.test("clashes and names", () => {
	assert.deepEqual(clashes(preview()).map((p) => p.id), ["AI Dock"]);
	assert.equal(displayName("Work/Deep"), "Work / Deep");
	assert.equal(displayName("Default"), "Default");
});
