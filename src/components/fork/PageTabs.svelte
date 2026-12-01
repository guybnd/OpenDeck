<!-- fork: deck pages (profiles) as tabs above the hardware view (redesign B). Switching goes through
     ProfileManager.setProfile so its menu, the deck and the editor stay in step. -->
<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Plus from "phosphor-svelte/lib/Plus";

	import { profileManager } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";

	export let device: DeviceInfo;
	export let profile: Profile | undefined;

	let pages: string[] = [];
	async function load(id: string) {
		pages = (await invoke<string[]>("get_profiles", { device: id })).sort((a, b) => order(a) - order(b) || a.localeCompare(b));
	}
	// AI Dock's own pages first, in the order you use them.
	function order(id: string): number {
		const i = ["AI Dock", "AI Dock Menu", "AI Dock Launchpad"].indexOf(id);
		return i == -1 ? 3 : i;
	}
	$: if (device) load(device.id);
	$: if (profile && !pages.includes(profile.id)) load(device.id);

	const label = (id: string) => (id.includes("/") ? id.split("/")[1] : id);

	let adding = false;
	let name = "";
	let input: HTMLInputElement;
	$: if (adding && input) input.focus();

	async function add() {
		const id = name.trim();
		adding = false;
		name = "";
		if (!id || !/^[a-zA-Z0-9_ ]+(\/[a-zA-Z0-9_ ]+)?$/.test(id)) return;
		await $profileManager?.setProfile(id);
		await load(device.id);
	}
</script>

<div class="flex items-center gap-1 overflow-x-auto px-3 pb-2" role="tablist" aria-label="Deck pages">
	{#each pages as id (id)}
		<button
			role="tab"
			aria-selected={profile?.id == id}
			class="shrink-0 rounded-lg px-3 py-1 text-sm transition-colors {profile?.id == id
				? 'bg-neutral-700 text-neutral-100'
				: 'text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200'}"
			title={id}
			on:click={() => $profileManager?.setProfile(id)}
		>
			{label(id)}
		</button>
	{/each}
	{#if adding}
		<input
			bind:this={input}
			bind:value={name}
			class="w-32 rounded-lg border border-neutral-600 bg-neutral-700 px-2 py-0.5 text-sm text-neutral-200"
			placeholder="Page name"
			on:keydown={(e) => {
				if (e.key == "Enter") add();
				if (e.key == "Escape") adding = false;
			}}
			on:blur={add}
		/>
	{:else}
		<button class="flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 text-sm text-neutral-400 hover:bg-neutral-800" on:click={() => (adding = true)}>
			<Plus size="14" /> Page
		</button>
	{/if}
	<span class="ml-auto flex shrink-0 items-center gap-1.5 pl-3 text-xs text-neutral-500" title="Edits apply to the deck as you make them">
		<span class="h-1.5 w-1.5 rounded-full bg-emerald-500"></span> Live
	</span>
</div>
