// fork: tests for the push-to-talk plugin's build helpers. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { clangArgs, newest } from "../../../plugins/com.guybnd.aideck.whisper.sdPlugin/build.ts";

Deno.test("newest picks the highest dotted version", () => {
	assert.equal(newest(["10.0.19041.0", "10.0.26100.0", "10.0.22621.0", "wdf"]), "10.0.26100.0");
	assert.equal(newest(["14.9.1", "14.44.35207"]), "14.44.35207");
	assert.equal(newest(["23"]), "23");
	assert.equal(newest([]), undefined);
});

Deno.test("clang args are quoted, forward-slashed -I flags", () => {
	assert.equal(
		clangArgs(["C:\\Program Files\\LLVM\\bin\\..\\lib\\clang\\23\\include", "C:\\Kits\\um\\"]),
		'"-IC:/Program Files/LLVM/bin/../lib/clang/23/include" "-IC:/Kits/um"',
	);
	assert.equal(clangArgs([]), "");
});
