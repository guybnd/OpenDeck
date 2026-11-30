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
if (
	!(await new Deno.Command("cargo", { args: ["install", "--locked", "--path", ".", "--target", target, "--root", join(outDir, target)] }).spawn().status)
		.success
)
	Deno.exit(1);
