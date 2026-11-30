import { defineConfig } from "vite";

import { sveltekit } from "@sveltejs/kit/vite";
import tailwindcss from "@tailwindcss/vite";

// fork: task worktrees sit in <checkout>/.worktrees; the main checkout's dev server must not watch them.
// Root-relative so a dev server running inside a worktree still watches its own files.
// URL, not node:path: the project has no Node type declarations (svelte-check). Case-folded for Windows drive letters.
const worktrees = decodeURIComponent(new URL("./.worktrees/", import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, "$1").toLowerCase();

export default defineConfig({
	plugins: [sveltekit(), tailwindcss()],
	css: {
		transformer: "lightningcss",
	},
	clearScreen: false,
	server: {
		watch: {
			// fork: Event Horizon writes .flux-store/*.tmp files that crash the watcher.
			ignored: ["**/src-tauri/**", "**/target/**", "**/.flux/**", "**/.flux-store/**", (p: string) => p.replace(/\\/g, "/").toLowerCase().startsWith(worktrees)],
		},
		fs: {
			allow: ["./translations"],
		},
	},
});
