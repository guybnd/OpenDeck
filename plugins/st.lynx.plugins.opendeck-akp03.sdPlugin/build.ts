/// <reference lib="deno.ns" />
// fork: builds the vendored opendeck-akp03 device plugin (Mirabox N3 / Ajazz AKP03) as a builtin.
// Called by src-tauri/build.rs as `deno run build.ts <outDir> <rustTarget>`, like the starter pack.
// Keeps the vendored tree pristine: upstream's manifest.json is copied as-is and the binary is
// renamed to the CodePath{Win,Lin,Mac} names it expects. No imports, so no remote deps to lock.

export function binaryName(target: string): { built: string; shipped: string } {
	if (target.includes("windows")) return { built: "opendeck-akp03.exe", shipped: "opendeck-akp03-win.exe" };
	if (target.includes("apple")) return { built: "opendeck-akp03", shipped: "opendeck-akp03-mac" };
	return { built: "opendeck-akp03", shipped: "opendeck-akp03-linux" };
}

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
	// build.rs passes fs::canonicalize output, which on Windows is a verbatim `\\?\E:\...` path.
	// Verbatim paths reject `/` separators, so drop the prefix before joining with `/`.
	const outDir = Deno.args[0].replace(/^\\\\\?\\/, "");
	const target = Deno.args[1];

	await Deno.remove(outDir, { recursive: true }).catch((error) => {
		if (!(error instanceof Deno.errors.NotFound)) throw error;
	});
	await copyDir("assets", `${outDir}/assets`);
	await Deno.copyFile("manifest.json", `${outDir}/manifest.json`);
	await Deno.copyFile("LICENSE", `${outDir}/LICENSE`);

	// --locked: build exactly the vendored Cargo.lock (pinned mirajazz etc.), never re-resolve.
	const args = ["build", "--release", "--locked", "--target", target, "--target-dir", "target"];
	// Under `cargo clippy -D warnings` the clippy wrapper leaks into this nested build via env and
	// lints vendored upstream code we don't own. Drop it so the plugin builds with plain rustc.
	const env = Deno.env.toObject();
	for (const key of ["RUSTC_WORKSPACE_WRAPPER", "CLIPPY_ARGS", "CLIPPY_CONF_DIR"]) delete env[key];
	if (!(await new Deno.Command("cargo", { args, env, clearEnv: true }).spawn().status).success) Deno.exit(1);

	const { built, shipped } = binaryName(target);
	await Deno.copyFile(`target/${target}/release/${built}`, `${outDir}/${shipped}`);
}
