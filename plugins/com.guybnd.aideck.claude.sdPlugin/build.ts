/// <reference lib="deno.ns" />
// fork: builds the AI Dock Claude Code plugin as a builtin. Called by src-tauri/build.rs as
// `deno run build.ts <outDir> <rustTarget>`, like the starter pack. No imports, so no remote deps.

async function copyDir(from: string, to: string) {
	await Deno.mkdir(to, { recursive: true });
	for await (const entry of Deno.readDir(from)) {
		const src = `${from}/${entry.name}`;
		const dst = `${to}/${entry.name}`;
		if (entry.isDirectory) await copyDir(src, dst);
		else await Deno.copyFile(src, dst);
	}
}

if (import.meta.main) {
	if (Deno.args.length < 2) Deno.exit(1);
	// build.rs passes a verbatim `\\?\E:\...` path on Windows, which rejects `/` separators.
	const outDir = Deno.args[0].replace(/^\\\\\?\\/, "");
	const target = Deno.args[1];

	await Deno.remove(outDir, { recursive: true }).catch((error) => {
		if (!(error instanceof Deno.errors.NotFound)) throw error;
	});
	await copyDir("assets", outDir);

	const args = ["build", "--release", "--locked", "--target", target, "--target-dir", "target"];
	// Under `cargo clippy` the wrapper leaks into this nested build via env; build with plain rustc.
	const env = Deno.env.toObject();
	for (const key of ["RUSTC_WORKSPACE_WRAPPER", "CLIPPY_ARGS", "CLIPPY_CONF_DIR"]) delete env[key];
	if (!(await new Deno.Command("cargo", { args, env, clearEnv: true }).spawn().status).success) Deno.exit(1);

	const exe = target.includes("windows") ? "aideck-claude.exe" : "aideck-claude";
	await Deno.mkdir(`${outDir}/${target}/bin`, { recursive: true });
	await Deno.copyFile(`target/${target}/release/${exe}`, `${outDir}/${target}/bin/${exe}`);
}
