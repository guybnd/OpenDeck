import { defineConfig } from "vite";

import { sveltekit } from "@sveltejs/kit/vite";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
	plugins: [sveltekit(), tailwindcss()],
	css: {
		transformer: "lightningcss",
	},
	clearScreen: false,
	server: {
		watch: {
			// fork: Event Horizon writes .flux-store/*.tmp files that crash the watcher.
			ignored: ["**/src-tauri/**", "**/target/**", "**/.flux/**", "**/.flux-store/**"],
		},
		fs: {
			allow: ["./translations"],
		},
	},
});
