<!-- fork: small "AI Dock" pill in the nav so the fork is obvious at a glance. -->
<script lang="ts">
	import { FORK_ACCENT, FORK_NAME, FORK_REPO_URL } from "$lib/fork/brand";

	import { invoke } from "@tauri-apps/api/core";
</script>

<div class="fixed top-0 left-0 right-0 h-0.5 pointer-events-none z-50" style="background-color: {FORK_ACCENT}"></div>

<button
	class="flex flex-row items-center px-2 py-1 text-xs font-semibold tracking-wide rounded-lg border"
	style="color: {FORK_ACCENT}; border-color: {FORK_ACCENT}; background-color: {FORK_ACCENT}1f"
	title="{FORK_NAME}, a fork of OpenDeck"
	on:click={() => invoke("open_url", { url: FORK_REPO_URL })}
>
	{FORK_NAME}
</button>
