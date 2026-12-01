/// <reference lib="deno.ns" />
// fork: builds the AI Dock push-to-talk plugin (local Whisper) as a builtin. Called by
// src-tauri/build.rs as `deno run build.ts <outDir> <rustTarget>`. No imports, so no remote deps.
// Optional: whisper.cpp needs CMake. If it's missing, the plugin is skipped (not bundled)
// instead of failing the whole app build.

async function copyDir(from: string, to: string) {
	await Deno.mkdir(to, { recursive: true });
	for await (const entry of Deno.readDir(from)) {
		const src = `${from}/${entry.name}`;
		const dst = `${to}/${entry.name}`;
		if (entry.isDirectory) await copyDir(src, dst);
		else await Deno.copyFile(src, dst);
	}
}

async function works(cmd: string, env: Record<string, string>): Promise<boolean> {
	try {
		return (await new Deno.Command(cmd, { args: ["--version"], env, stdout: "null", stderr: "null" }).output()).success;
	} catch {
		return false;
	}
}

/// `deno task` (how `tauri dev` runs) drops env vars whose names aren't plain identifiers, so
/// `ProgramFiles(x86)` goes missing and Build Tools' CMake / the Windows SDK aren't found.
export function withProgramFilesX86(env: Record<string, string>): Record<string, string> {
	if (!env["ProgramFiles(x86)"] && (env["OS"] === "Windows_NT" || env["ProgramFiles"])) {
		env["ProgramFiles(x86)"] = env["ProgramFiles"] ? `${env["ProgramFiles"]} (x86)` : "C:\\Program Files (x86)";
	}
	return env;
}

/// CMake on PATH, or the copy Visual Studio (Build Tools) ships.
export async function findCmake(env: Record<string, string>): Promise<string | undefined> {
	if (await works("cmake", env)) return "cmake";
	if (Deno.build.os !== "windows") return undefined;
	for (const root of [env["ProgramFiles(x86)"], env["ProgramFiles"]]) {
		if (!root) continue;
		for (const ver of ["2022", "2019"]) {
			for (const ed of ["BuildTools", "Community", "Professional", "Enterprise"]) {
				const bin = `${root}\\Microsoft Visual Studio\\${ver}\\${ed}\\Common7\\IDE\\CommonExtensions\\Microsoft\\CMake\\CMake\\bin`;
				if (await works(`${bin}\\cmake.exe`, env)) return bin;
			}
		}
	}
	return undefined;
}

async function exists(path: string): Promise<boolean> {
	try {
		await Deno.stat(path);
		return true;
	} catch {
		return false;
	}
}

/// Folder holding libclang.dll: $LIBCLANG_PATH, or the default LLVM install.
export async function findLibclang(env: Record<string, string>): Promise<string | undefined> {
	const candidates = [env["LIBCLANG_PATH"], `${env["ProgramFiles"] ?? "C:\\Program Files"}\\LLVM\\bin`];
	for (const dir of candidates) {
		if (dir && (await exists(`${dir}\\libclang.dll`))) return dir;
	}
	return undefined;
}

async function subdirs(dir: string): Promise<string[]> {
	const names: string[] = [];
	try {
		for await (const e of Deno.readDir(dir)) if (e.isDirectory) names.push(e.name);
	} catch {
		// missing folder
	}
	return names;
}

/// Highest dotted version among folder names (e.g. "10.0.26100.0", "14.44.35207").
export function newest(names: string[]): string | undefined {
	const parts = (v: string) => v.split(".").map((n) => parseInt(n, 10) || 0);
	return names
		.filter((n) => /^\d+(\.\d+)*$/.test(n))
		.sort((a, b) => {
			const [x, y] = [parts(a), parts(b)];
			for (let i = 0; i < Math.max(x.length, y.length); i++) {
				if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
			}
			return 0;
		})
		.at(-1);
}

/// Header folders clang needs to parse whisper.h on Windows: its own builtin headers plus the
/// MSVC and Windows SDK ones. `INCLUDE` (a VS dev shell) wins; otherwise found on disk.
export async function windowsIncludes(env: Record<string, string>, libclang: string): Promise<string[]> {
	const dirs: string[] = [];
	const llvm = `${libclang}\\..\\lib\\clang`;
	const clangVer = newest(await subdirs(llvm));
	if (clangVer) dirs.push(`${llvm}\\${clangVer}\\include`);
	if (env["INCLUDE"]) return [...dirs, ...env["INCLUDE"].split(";").filter(Boolean)];
	for (const root of [env["ProgramFiles(x86)"], env["ProgramFiles"]]) {
		if (!root) continue;
		for (const year of await subdirs(`${root}\\Microsoft Visual Studio`)) {
			for (const edition of await subdirs(`${root}\\Microsoft Visual Studio\\${year}`)) {
				const msvc = `${root}\\Microsoft Visual Studio\\${year}\\${edition}\\VC\\Tools\\MSVC`;
				const ver = newest(await subdirs(msvc));
				if (ver && !dirs.some((d) => d.includes("\\VC\\Tools\\MSVC\\"))) dirs.push(`${msvc}\\${ver}\\include`);
			}
		}
	}
	const kits = `${env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)"}\\Windows Kits\\10\\Include`;
	const sdk = newest(await subdirs(kits));
	if (sdk) for (const part of ["ucrt", "um", "shared"]) dirs.push(`${kits}\\${sdk}\\${part}`);
	return dirs;
}

/// BINDGEN_EXTRA_CLANG_ARGS value: quoted `-I` flags with forward slashes (bindgen splits it
/// shell-style, and backslashes or spaces would break that).
export function clangArgs(dirs: string[]): string {
	return dirs.map((d) => `"-I${d.replaceAll("\\", "/").replace(/\/+$/, "")}"`).join(" ");
}

/// Cargo target dir for the nested build. On Windows, whisper.cpp's CMake try-compile paths
/// under `<checkout>\.worktrees\<task>\plugins\…\target\<triple>\…` pass MAX_PATH (MSBuild's
/// FileTracker ignores LongPathsEnabled), so build in a short folder instead. One folder shared
/// by every checkout and worktree: whisper.cpp (CUDA) compiles once, not once per worktree.
/// Cargo locks it, so parallel builds take turns. dev.ps1 points the plugin's own checks here too.
export function targetDir(windows: boolean, localAppData?: string): string {
	if (!windows || !localAppData) return "target";
	return `${localAppData}\\aideck\\t\\w`;
}

/// fork (AIDECK-71): cargo gives this crate the same unit hash in every checkout, so in the shared folder each
/// checkout rebuilt and relinked it over the others, and the new exe made src-tauri rebuild opendeck. A
/// per-checkout codegen-units value on just this crate keeps one warm copy per checkout (deps stay shared).
/// Release default is 16, so 16..271.
export function checkoutCodegenUnits(dir: string): number {
	let h = 2166136261;
	for (const c of dir.toLowerCase()) h = Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0;
	return 16 + (h % 256);
}

/// fork (AIDECK-71): src-tauri's build script runs this with cargo's build-script env (OUT_DIR, CARGO_MANIFEST_DIR,
/// PROFILE, CARGO_CFG_*, ...), which differs between clippy and test and between checkouts. Deps read some of it
/// (ring: CARGO_MANIFEST_DIR), so the nested build went dirty and relinked every time, and the new exe made
/// src-tauri rebuild opendeck. Drop it so the nested build sees the same env from every caller.
export function nestedCargoEnv(env: Record<string, string>): Record<string, string> {
	const out: Record<string, string> = {};
	const outer = /^(CARGO_(?!HOME$)|CARGO$|DEP_|RUSTC|RUSTDOC|CLIPPY_|OUT_DIR$|TARGET$|HOST$|PROFILE$|OPT_LEVEL$|DEBUG$|NUM_JOBS$)/i;
	for (const [key, value] of Object.entries(env)) if (!outer.test(key)) out[key] = value;
	return out;
}

/// Old per-checkout target dirs (`aideck\t\<8 hex>`, before the shared one): safe to delete.
export function staleTargetDirs(names: string[]): string[] {
	return names.filter((n) => /^[0-9a-f]{8}$/.test(n));
}

async function mtime(path: string): Promise<number> {
	try {
		return (await Deno.stat(path)).mtime?.getTime() ?? 0;
	} catch {
		return 0;
	}
}

/// First build with the shared dir: take over the newest old per-checkout dir (rename, no copy),
/// so the switch doesn't cost a cold CUDA build. Best effort.
async function adoptNewestOldTarget(shared: string, target: string): Promise<boolean> {
	const root = shared.replace(/\\[^\\]+$/, "");
	let best: string | undefined;
	let bestTime = 0;
	for (const name of staleTargetDirs(await subdirs(root))) {
		const t = await mtime(`${root}\\${name}\\${target}\\release\\aideck-whisper.exe`);
		if (t > bestTime) [best, bestTime] = [name, t];
	}
	if (!best) return false;
	try {
		await Deno.rename(`${root}\\${best}`, shared);
		console.warn(`aideck-whisper: reusing ${root}\\${best} as ${shared}`);
		return true;
	} catch {
		return false;
	}
}

/// CUDA runtime DLLs the GPU build loads at run time (copied next to the exe so the plugin runs
/// without the toolkit on PATH).
export function cudaRuntimeDlls(names: string[]): string[] {
	return names.filter((n) => /^(cudart|cublas|cublasLt)64_\d+\.dll$/i.test(n)).sort();
}

/// The toolkit's DLL folder: `bin` (CUDA 12) or `bin\x64` (CUDA 13).
async function cudaBin(cudaPath: string): Promise<string | undefined> {
	for (const dir of [`${cudaPath}/bin/x64`, `${cudaPath}/bin`]) {
		try {
			for await (const entry of Deno.readDir(dir)) if (/^cudart64_/i.test(entry.name)) return dir;
		} catch {
			// not this layout
		}
	}
}

/// `CUDA_PATH*` values (CUDA_PATH, CUDA_PATH_V12_9, …) from `reg query` output.
export function cudaVars(output: string): Record<string, string> {
	const vars: Record<string, string> = {};
	for (const m of output.matchAll(/^\s*(CUDA_PATH\w*)\s+REG_(?:EXPAND_)?SZ\s+(.+?)\s*$/gmi)) vars[m[1].toUpperCase()] = m[2];
	return vars;
}

/// The machine-wide CUDA_PATH* vars, for shells started before the CUDA install, which would
/// otherwise silently build for CPU (CMake needs CUDA_PATH, MSBuild's CUDA props CUDA_PATH_Vx_y).
async function machineCudaVars(): Promise<Record<string, string>> {
	try {
		const out = await new Deno.Command("reg", {
			args: ["query", "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"],
			stdout: "piped",
			stderr: "null",
		}).output();
		return out.success ? cudaVars(new TextDecoder().decode(out.stdout)) : {};
	} catch {
		return {};
	}
}

if (import.meta.main && Deno.args[0] === "--clang-args") {
	// For dev.ps1, which runs this plugin's cargo steps directly.
	const env = nestedCargoEnv(withProgramFilesX86(Deno.env.toObject()));
	const libclang = await findLibclang(env);
	if (libclang) console.log(clangArgs(await windowsIncludes(env, libclang)));
	Deno.exit(0);
}

if (import.meta.main) {
	if (Deno.args.length < 2) Deno.exit(1);
	// build.rs passes a verbatim `\\?\E:\...` path on Windows, which rejects `/` separators.
	const outDir = Deno.args[0].replace(/^\\\\\?\\/, "");
	const target = Deno.args[1];

	await Deno.remove(outDir, { recursive: true }).catch((error) => {
		if (!(error instanceof Deno.errors.NotFound)) throw error;
	});

	const env = nestedCargoEnv(withProgramFilesX86(Deno.env.toObject()));
	// Release installers leave push-to-talk out: it ships as its own optional plugin file
	// (scripts/fork/release.ps1), since the GPU build alone is ~800 MB.
	if (env["AIDECK_SKIP_WHISPER"]) {
		console.warn("aideck-whisper: AIDECK_SKIP_WHISPER set, not bundling the push-to-talk plugin.");
		Deno.exit(0);
	}
	// Under `cargo clippy` the wrapper leaks into this nested build via env; build with plain rustc.
	for (const key of ["RUSTC_WORKSPACE_WRAPPER", "CLIPPY_ARGS", "CLIPPY_CONF_DIR"]) delete env[key];
	const cmake = await findCmake(env);
	if (!cmake) {
		console.warn("aideck-whisper: CMake not found, skipping the push-to-talk plugin.");
		Deno.exit(0);
	}
	// whisper-rs-sys's bundled bindings are generated on Linux and have the wrong layouts on
	// Windows, so there we generate them, which needs libclang (LLVM).
	if (target.includes("windows")) {
		const libclang = await findLibclang(env);
		if (!libclang) {
			console.warn("aideck-whisper: libclang (LLVM) not found, skipping the push-to-talk plugin. Install: winget install LLVM.LLVM");
			Deno.exit(0);
		}
		env["LIBCLANG_PATH"] = libclang;
		// Without these, clang can't find stdbool.h / stdio.h and bindgen falls back to the
		// (wrong-layout) bundled bindings.
		if (!env["BINDGEN_EXTRA_CLANG_ARGS"]) {
			env["BINDGEN_EXTRA_CLANG_ARGS"] = clangArgs(await windowsIncludes(env, libclang));
		}
	} else {
		env["WHISPER_DONT_GENERATE_BINDINGS"] = "1";
	}
	if (cmake !== "cmake") env["PATH"] = `${cmake};${env["PATH"] ?? env["Path"] ?? ""}`;

	const targetPath = targetDir(target.includes("windows"), env["LOCALAPPDATA"]);
	const adopted = targetPath !== "target" && !(await exists(targetPath)) && (await adoptNewestOldTarget(targetPath, target));
	const args = ["build", "--release", "--locked", "--target", target, "--target-dir", targetPath];
	if (targetPath !== "target") args.push("--config", `profile.release.package.aideck-whisper.codegen-units=${checkoutCodegenUnits(Deno.cwd())}`);
	// GPU build when the CUDA toolkit is installed (Windows). OPENDECK_WHISPER_CPU=1 forces CPU.
	const windows = target.includes("windows");
	if (windows && !env["OPENDECK_WHISPER_CPU"] && !env["CUDA_PATH"]) {
		for (const [key, value] of Object.entries(await machineCudaVars())) env[key] ??= value;
	}
	const cudaPath = windows && !env["OPENDECK_WHISPER_CPU"] ? env["CUDA_PATH"] : undefined;
	if (windows && !cudaPath) {
		console.warn("aideck-whisper: CUDA toolkit not found, building for CPU only.");
	}
	if (cudaPath) {
		args.push("--features", "cuda");
		// Only this PC's GPU architecture: building every one takes far longer.
		env["CUDAARCHS"] ??= "native";
		console.warn(`aideck-whisper: building with CUDA from ${cudaPath} (CUDAARCHS=${env["CUDAARCHS"]})`);
	}
	const build = async () => (await new Deno.Command("cargo", { args, env, clearEnv: true }).spawn().status).success;
	if (!(await build())) {
		// A moved folder can confuse CMake's cache (it records its own path): start that one clean.
		if (!adopted) Deno.exit(1);
		console.warn(`aideck-whisper: build in the reused folder failed, retrying clean in ${targetPath}`);
		await Deno.remove(targetPath, { recursive: true });
		if (!(await build())) Deno.exit(1);
	}

	await copyDir("assets", outDir);
	const exe = target.includes("windows") ? "aideck-whisper.exe" : "aideck-whisper";
	await Deno.mkdir(`${outDir}/${target}/bin`, { recursive: true });
	await Deno.copyFile(`${targetPath}/${target}/release/${exe}`, `${outDir}/${target}/bin/${exe}`);
	if (targetPath !== "target") {
		// Each old per-checkout folder held a full CUDA build (GBs). Best effort: one still in use fails and stays.
		const root = targetPath.replace(/\\[^\\]+$/, "");
		for (const name of staleTargetDirs(await subdirs(root))) {
			await Deno.remove(`${root}\\${name}`, { recursive: true }).catch(() => {});
		}
	}
	if (cudaPath) {
		const bin = await cudaBin(cudaPath);
		if (!bin) throw new Error(`no CUDA runtime DLLs under ${cudaPath}\\bin`);
		const names: string[] = [];
		for await (const entry of Deno.readDir(bin)) names.push(entry.name);
		for (const dll of cudaRuntimeDlls(names)) await Deno.copyFile(`${bin}/${dll}`, `${outDir}/${target}/bin/${dll}`);
	}
}
