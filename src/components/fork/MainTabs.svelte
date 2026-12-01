<!-- fork: top tab bar. Mission Control ("Sessions") is home; "Deck" holds upstream's layout editor. -->
<script lang="ts">
	import type { MainTab } from "$lib/fork/mainTab";

	import { feedState } from "$lib/fork/feedStore";
	import { FORK_NAME } from "$lib/fork/brand";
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

<div class="ad-topbar" role="tablist">
	<span class="flex items-center gap-2 pr-1">
		<span class="ad-logo" aria-hidden="true"></span>
		<span class="ad-wordmark">{FORK_NAME}</span>
	</span>
	<div class="ad-seg">
		{#each TABS as [id, label]}
			<button role="tab" aria-selected={$mainTab == id} class="ad-seg-item" on:click={() => ($mainTab = id)}>
				{label}
				{#if id == "sessions" && needs > 0}
					<span class="ad-count">{needs}</span>
				{/if}
			</button>
		{/each}
	</div>
</div>
