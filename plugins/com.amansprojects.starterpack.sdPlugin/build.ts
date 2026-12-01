/// <reference lib="deno.ns" />
// deno-lint-ignore-file no-import-prefix

import { copy } from "jsr:@std/fs@^1.0";
import { join } from "jsr:@std/path@^1.0";

if (Deno.args.length < 2) Deno.exit(1);
const outDir = Deno.args[0];
const target = Deno.args[1];

try {
	await Deno.remove(outDir, { recursive: true });
} catch (error: any) {
	if (!(error instanceof Deno.errors.NotFound)) {
		throw error;
	}
}

await copy("assets", outDir);
// fork: --locked builds the committed Cargo.lock exactly.
// fork (AIDECK-71): `cargo install` built in a fresh temp dir every time, so each run relinked a new exe (new
// PE timestamp) into target/plugins, and src-tauri's build script (rerun-if-changed on it) and the opendeck
// crate rebuilt on every clippy/test. Build in the plugin's own target dir (warm, no relink when unchanged),
// with the clippy wrapper stripped like our other plugins, and copy the exe to where `cargo install` put it.
const env = Deno.env.toObject();
for (const key of ["RUSTC_WORKSPACE_WRAPPER", "CLIPPY_ARGS", "CLIPPY_CONF_DIR"]) delete env[key];
const args = ["build", "--release", "--locked", "--target", target, "--target-dir", "target"];
if (!(await new Deno.Command("cargo", { args, env, clearEnv: true }).spawn().status).success) Deno.exit(1);
const exe = target.includes("windows") ? "opendeck-starterpack.exe" : "opendeck-starterpack";
await Deno.mkdir(join(outDir, target, "bin"), { recursive: true });
await Deno.copyFile(join("target", target, "release", exe), join(outDir, target, "bin", exe));
