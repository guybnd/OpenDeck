<!-- fork: top tab bar. Mission Control ("Sessions") is home; "Deck" holds upstream's layout editor. -->
<script lang="ts">
	import type { MainTab } from "$lib/fork/mainTab";

	import { feedState } from "$lib/fork/feedStore";
	import { FORK_ACCENT, FORK_NAME } from "$lib/fork/brand";
	import { mainTab } from "$lib/fork/mainTab";

	import { listen } from "@tauri-apps/api/event";
	import { onDestroy } from "svelte";

	// The tray panel's "Open AI Dock" / "Edit deck…" pick the tab.
	const unlisten = listen<string>("fork://tab", ({ payload }) => {
		if (payload == "sessions" || payload == "deck") $mainTab = payload;
	});
	onDestroy(() => unlisten.then((f) => f()));

	const TABS: [MainTab, string][] = [
		["sessions", "Sessions"],
		["deck", "Deck"],
	];

	$: needs = $feedState.feed?.sessions.filter((s) => s.state == "waiting").length ?? 0;
</script>

<div class="flex shrink-0 items-center gap-1 border-b border-neutral-700/70 px-3 pt-2" role="tablist">
	<span class="mr-3 text-sm font-semibold tracking-wide" style="color: {FORK_ACCENT}">{FORK_NAME}</span>
	{#each TABS as [id, label]}
		<button
			role="tab"
			aria-selected={$mainTab == id}
			class="-mb-px flex items-center gap-1.5 rounded-t-lg border-b-2 px-3 py-1.5 text-sm transition-colors"
			class:border-transparent={$mainTab != id}
			class:text-neutral-400={$mainTab != id}
			class:hover:text-neutral-200={$mainTab != id}
			class:text-neutral-100={$mainTab == id}
			style={$mainTab == id ? `border-color: ${FORK_ACCENT}` : ""}
			on:click={() => ($mainTab = id)}
		>
			{label}
			{#if id == "sessions" && needs > 0}
				<span class="rounded-full bg-amber-500 px-1.5 text-xs font-semibold text-neutral-900">{needs}</span>
			{/if}
		</button>
	{/each}
</div>
