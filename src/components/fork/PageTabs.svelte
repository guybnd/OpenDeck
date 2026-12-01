<!-- fork: deck pages (profiles) as tabs above the hardware view (redesign B). Switching goes through
     ProfileManager.setProfile so its menu, the deck and the editor stay in step. -->
<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Plus from "phosphor-svelte/lib/Plus";
	import SlidersHorizontal from "phosphor-svelte/lib/SlidersHorizontal";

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

<div class="flex items-center gap-2 overflow-x-auto px-5 pb-3" role="tablist" aria-label="Deck pages">
	<div class="ad-seg">
		{#each pages as id (id)}
			<button role="tab" aria-selected={profile?.id == id} class="ad-seg-item shrink-0" title={id} on:click={() => $profileManager?.setProfile(id)}>
				{label(id)}
			</button>
		{/each}
	</div>
	{#if adding}
		<input
			bind:this={input}
			bind:value={name}
			class="ad-input w-32"
			placeholder="Page name"
			on:keydown={(e) => {
				if (e.key == "Enter") add();
				if (e.key == "Escape") adding = false;
			}}
			on:blur={add}
		/>
	{:else}
		<button class="ad-btn ad-btn--sm ad-btn--ghost shrink-0" on:click={() => (adding = true)}>
			<Plus size="14" /> Page
		</button>
	{/if}
	<button class="ad-btn ad-btn--sm ad-btn--ghost shrink-0" title="Rename, delete and auto-switch pages" on:click={() => $profileManager?.openEditor()}>
		<SlidersHorizontal size="14" /> Manage
	</button>
	<span class="ad-pill ml-auto shrink-0" title="Edits apply to the deck as you make them">
		<span class="ad-dot ad-dot--ok ad-dot--live"></span> Live
	</span>
</div>
