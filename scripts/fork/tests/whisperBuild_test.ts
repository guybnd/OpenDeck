// fork: tests for the push-to-talk plugin's build helpers. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { clangArgs, cudaRuntimeDlls, newest, targetDir } from "../../../plugins/com.guybnd.aideck.whisper.sdPlugin/build.ts";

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

Deno.test("windows builds go to a short per-checkout target dir", async () => {
	const local = "C:\\Users\\Guy\\AppData\\Local";
	const a = await targetDir("E:\\Git\\aideck\\.worktrees\\a\\plugins\\w", true, local);
	const b = await targetDir("E:\\Git\\aideck\\.worktrees\\b\\plugins\\w", true, local);
	assert.match(a, /^C:\\Users\\Guy\\AppData\\Local\\aideck\\t\\[0-9a-f]{8}$/);
	assert.notEqual(a, b);
	assert.equal(a, await targetDir("e:\\git\\aideck\\.worktrees\\a\\plugins\\w", true, local));
	assert.equal(await targetDir("/home/guy/aideck", false, local), "target");
	assert.equal(await targetDir("E:\\x", true, undefined), "target");
});

Deno.test("only the CUDA runtime DLLs are bundled", () => {
	assert.deepEqual(
		cudaRuntimeDlls(["nvcc.exe", "cublasLt64_12.dll", "cudart64_12.dll", "cublas64_12.dll", "cufft64_11.dll", "cudart32_12.dll"]),
		["cublas64_12.dll", "cublasLt64_12.dll", "cudart64_12.dll"],
	);
});
