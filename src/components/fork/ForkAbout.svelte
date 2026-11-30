<!-- fork: one line in Settings saying this build is the AI Dock fork. -->
<script lang="ts">
	import { FORK_ACCENT, FORK_NAME, FORK_REPO_URL, UPSTREAM_REPO_URL } from "$lib/fork/brand";

	import { invoke } from "@tauri-apps/api/core";
</script>

<span class="text-xs text-neutral-400">
	<span class="font-semibold" style="color: {FORK_ACCENT}">{FORK_NAME}</span>, a fork of
	<button on:click={() => invoke("open_url", { url: UPSTREAM_REPO_URL })} class="underline">OpenDeck</button>
	·
	<button on:click={() => invoke("open_url", { url: FORK_REPO_URL })} class="underline">guybnd/OpenDeck</button>
</span>
