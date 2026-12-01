// fork: guards for scripts/fork/dev.ps1. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";

const dev = Deno.readTextFileSync(new URL("../dev.ps1", import.meta.url));

// AIDECK-79: under -WhenIdle, dev.ps1 runs with *> redirected and EAP 'Stop'; a bare native call that writes
// stderr (cargo always does) throws, and the error never reaches the log. The pre-swap build must go via cmd 2>&1.
Deno.test("restart build can't die on cargo's stderr", () => {
	const restart = dev.slice(dev.indexOf("if ($Restart) {"));
	assert.match(restart, /cmd \/c "cargo build --no-default-features 2>&1"/);
	assert.ok(!/^\s*cargo build/m.test(restart), "bare cargo build in the -Restart path");
});

// AIDECK-79: a waiter loads dev.ps1 hours before it pulls; after a pull that moved HEAD it must hand off to the
// pulled copy (skipping lock, first wait and pull there) instead of running the stale one.
Deno.test("idle restart re-execs the pulled dev.ps1", () => {
	assert.match(dev, /\[switch\]\$Pulled/);
	assert.match(dev, /if \(\(git rev-parse HEAD\) -ne \$before\) \{[\s\S]*?& \$PSCommandPath @next/);
	assert.match(dev, /Pulled = \$true/);
	assert.match(dev, /if \(\$Restart -and \$Pull -and -not \$Pulled\)/);
});

// AIDECK-79: cargo hard-links target\debug\opendeck.exe to build\opendeck\<hash>\out\opendeck.exe; the running
// image is both, so -Restart must move the locked build-dir copy aside too, or linking fails (LNK1104).
Deno.test("restart moves the running build-dir exe aside", () => {
	assert.match(dev, /Join-Path \$target 'build\\opendeck'\) -Recurse -Filter 'opendeck\.exe'/);
	assert.match(dev, /Rename-Item \$f\.FullName "opendeck-old-/);
	assert.match(dev, /build\\\\opendeck\\\\\[\^\\\\\]\+\\\\out\\\\/, "dev-process regex must match the build-dir path");
});

// AIDECK-71: worktrees share one cargo target dir, and cargo gives a workspace member the same unit hash in
// every worktree, so a plain `@td` on the app or Claude plugin crates makes each worktree's -Test rebuild
// them (and rerun the app's build script). Those steps must carry the per-worktree profile override.
Deno.test("workspace crates on the shared target dir get per-worktree units", () => {
	const cargoSteps = dev.split("\n").filter((l) => /Name = '(cargo|claude plugin) (clippy|test)'/.test(l));
	assert.equal(cargoSteps.length, 4);
	for (const step of cargoSteps) {
		assert.ok(!/@td\b/.test(step), `uses the bare shared target dir: ${step.trim()}`);
		assert.ok(/@(appTd|claudeTd)\b/.test(step), `missing per-worktree override: ${step.trim()}`);
	}
	assert.match(dev, /profile\.dev\.package\.opendeck\.codegen-units=\$cgu/);
	assert.match(dev, /profile\.dev\.package\.aideck-claude\.codegen-units=\$cgu/);
});
