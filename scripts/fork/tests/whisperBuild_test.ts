// fork: tests for the push-to-talk plugin's build helpers. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";
import { checkoutCodegenUnits, clangArgs, nestedCargoEnv, cudaRuntimeDlls, cudaVars, newest, staleTargetDirs, targetDir, withProgramFilesX86 } from "../../../plugins/com.guybnd.aideck.whisper.sdPlugin/build.ts";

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

Deno.test("windows builds share one short target dir across checkouts", () => {
	const local = "C:\\Users\\Guy\\AppData\\Local";
	assert.equal(targetDir(true, local), "C:\\Users\\Guy\\AppData\\Local\\aideck\\t\\w");
	assert.equal(targetDir(false, local), "target");
	assert.equal(targetDir(true, undefined), "target");
});

Deno.test("only the old per-checkout target dirs are pruned", () => {
	assert.deepEqual(staleTargetDirs(["w", "1a2b3c4d", "deadbeef", "DEADBEEF", "1a2b3c4", "whisper"]), ["1a2b3c4d", "deadbeef"]);
});

Deno.test("only the CUDA runtime DLLs are bundled", () => {
	assert.deepEqual(
		cudaRuntimeDlls(["nvcc.exe", "cublasLt64_12.dll", "cudart64_12.dll", "cublas64_12.dll", "cufft64_11.dll", "cudart32_12.dll"]),
		["cublas64_12.dll", "cublasLt64_12.dll", "cudart64_12.dll"],
	);
});

Deno.test("reads the CUDA_PATH vars from reg query output", () => {
	const out = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment\r\n" +
		"    ComSpec    REG_EXPAND_SZ    %SystemRoot%\\system32\\cmd.exe\r\n" +
		"    CUDA_PATH    REG_SZ    C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA\\v12.9\r\n" +
		"    CUDA_PATH_V12_9    REG_SZ    C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA\\v12.9\r\n\r\n";
	assert.deepEqual(cudaVars(out), {
		CUDA_PATH: "C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA\\v12.9",
		CUDA_PATH_V12_9: "C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA\\v12.9",
	});
	assert.deepEqual(cudaVars("nothing"), {});
});

Deno.test("ProgramFiles(x86) is restored when deno task dropped it", () => {
	assert.equal(withProgramFilesX86({ ProgramFiles: "C:\\Program Files" })["ProgramFiles(x86)"], "C:\\Program Files (x86)");
	assert.equal(withProgramFilesX86({ "ProgramFiles(x86)": "D:\\X", ProgramFiles: "C:\\P" })["ProgramFiles(x86)"], "D:\\X");
	assert.equal(withProgramFilesX86({ HOME: "/home/guy" })["ProgramFiles(x86)"], undefined);
});

Deno.test("each checkout gets its own stable codegen-units for the shared whisper folder", () => {
	const main = checkoutCodegenUnits("E:\\Git\\aideck\\plugins\\com.guybnd.aideck.whisper.sdPlugin");
	const wt = checkoutCodegenUnits("E:\\Git\\aideck\\.worktrees\\doctor\\plugins\\com.guybnd.aideck.whisper.sdPlugin");
	assert.notEqual(main, wt);
	assert.equal(main, checkoutCodegenUnits("e:\\git\\AIDECK\\plugins\\com.guybnd.aideck.whisper.sdPlugin"));
	for (const n of [main, wt]) assert.ok(n >= 16 && n < 272);
});

Deno.test("nested build drops the outer build script's cargo env", () => {
	const env = nestedCargoEnv({ PATH: "p", CARGO_HOME: "h", RUSTUP_TOOLCHAIN: "stable", LIBCLANG_PATH: "l", CARGO_MANIFEST_DIR: "m", CARGO_CFG_WINDOWS: "", CARGO: "c", OUT_DIR: "o", PROFILE: "debug", RUSTC: "r", DEP_Z_INCLUDE: "d", CLIPPY_ARGS: "x", TARGET: "t" });
	assert.deepEqual(Object.keys(env).sort(), ["CARGO_HOME", "LIBCLANG_PATH", "PATH", "RUSTUP_TOOLCHAIN"]);
});
