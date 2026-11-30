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

if (import.meta.main) {
	if (Deno.args.length < 2) Deno.exit(1);
	// build.rs passes a verbatim `\\?\E:\...` path on Windows, which rejects `/` separators.
	const outDir = Deno.args[0].replace(/^\\\\\?\\/, "");
	const target = Deno.args[1];

	await Deno.remove(outDir, { recursive: true }).catch((error) => {
		if (!(error instanceof Deno.errors.NotFound)) throw error;
	});

	const env = Deno.env.toObject();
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
	} else {
		env["WHISPER_DONT_GENERATE_BINDINGS"] = "1";
	}
	if (cmake !== "cmake") env["PATH"] = `${cmake};${env["PATH"] ?? env["Path"] ?? ""}`;

	const args = ["build", "--release", "--locked", "--target", target, "--target-dir", "target"];
	if (!(await new Deno.Command("cargo", { args, env, clearEnv: true }).spawn().status).success) Deno.exit(1);

	await copyDir("assets", outDir);
	const exe = target.includes("windows") ? "aideck-whisper.exe" : "aideck-whisper";
	await Deno.mkdir(`${outDir}/${target}/bin`, { recursive: true });
	await Deno.copyFile(`target/${target}/release/${exe}`, `${outDir}/${target}/bin/${exe}`);
}
