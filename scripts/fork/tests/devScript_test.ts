// fork: guards for scripts/fork/dev.ps1. Run: deno test scripts/fork/tests
import assert from "node:assert/strict";

const dev = Deno.readTextFileSync(new URL("../dev.ps1", import.meta.url));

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
