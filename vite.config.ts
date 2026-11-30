import { defineConfig } from "vite";

import path from "node:path";

import { sveltekit } from "@sveltejs/kit/vite";
import tailwindcss from "@tailwindcss/vite";

// fork: task worktrees sit in <checkout>/.worktrees; the main checkout's dev server must not watch them.
// Root-relative so a dev server running inside a worktree still watches its own files.
const worktrees = path.resolve(".worktrees").replace(/\\/g, "/") + "/";

export default defineConfig({
	plugins: [sveltekit(), tailwindcss()],
	css: {
		transformer: "lightningcss",
	},
	clearScreen: false,
	server: {
		watch: {
			// fork: Event Horizon writes .flux-store/*.tmp files that crash the watcher.
			ignored: ["**/src-tauri/**", "**/target/**", "**/.flux/**", "**/.flux-store/**", (p: string) => p.replace(/\\/g, "/").startsWith(worktrees)],
		},
		fs: {
			allow: ["./translations"],
		},
	},
});
