<!-- fork: export the deck's whole layout to a .aidock file, or import one (src-tauri/src/fork/layout_share.rs). -->
<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";

	import Export from "phosphor-svelte/lib/Export";
	import DownloadSimple from "phosphor-svelte/lib/DownloadSimple";
	import Popup from "../Popup.svelte";

	import { clashes, displayName, type LayoutPreview, previewWarnings } from "$lib/fork/layoutShare";

	import { invoke } from "@tauri-apps/api/core";
	import { message } from "@tauri-apps/plugin-dialog";
	import { createEventDispatcher } from "svelte";

	export let device: DeviceInfo;

	const dispatch = createEventDispatcher<{ imported: string }>();
	let busy = false;
	let preview: LayoutPreview | null = null;

	async function fail(title: string, error: unknown) {
		console.error(error);
		await message(String(error), { title, kind: "error" });
	}

	async function exportLayout() {
		busy = true;
		try {
			const path: string | null = await invoke("fork_export_layout", { device: device.id });
			if (path) await message(`Saved every profile of ${device.name} to:\n${path}`, { title: "Layout exported" });
		} catch (error) {
			await fail("Couldn't export the layout", error);
		}
		busy = false;
	}

	async function pickLayout() {
		busy = true;
		try {
			preview = await invoke("fork_preview_layout", { device: device.id });
		} catch (error) {
			await fail("Couldn't read the layout file", error);
		}
		busy = false;
	}

	async function importLayout(replace: boolean) {
		if (!preview) return;
		busy = true;
		try {
			const shown: string = await invoke("fork_import_layout", { device: device.id, path: preview.path, replace });
			preview = null;
			dispatch("imported", shown);
		} catch (error) {
			await fail("Couldn't import the layout", error);
		}
		busy = false;
	}

	$: warnings = preview ? previewWarnings(preview, device) : [];
	$: clashing = preview ? clashes(preview) : [];
	$: exported = preview?.exported ? new Date(preview.exported).toLocaleString() : "";
</script>

<button
	class="ml-2 px-3 flex items-center text-neutral-300 bg-neutral-900 hover:bg-neutral-800 transition-colors border border-neutral-600 rounded-lg disabled:opacity-50"
	on:click={exportLayout}
	disabled={busy}
	title="Export layout: save every profile of this deck (keys, knobs, settings, images) to a file"
	aria-label="Export layout"
>
	<Export size={22} />
</button>
<button
	class="ml-2 px-3 flex items-center text-neutral-300 bg-neutral-900 hover:bg-neutral-800 transition-colors border border-neutral-600 rounded-lg disabled:opacity-50"
	on:click={pickLayout}
	disabled={busy}
	title="Import layout: load profiles from an AI Dock layout file"
	aria-label="Import layout"
>
	<DownloadSimple size={22} />
</button>

<Popup show={!!preview} label="Import layout">
	{#if preview}
		<button class="mr-1 float-right text-xl text-neutral-300" on:click={() => (preview = null)} aria-label="Cancel import">✕</button>
		<h2 class="text-xl font-semibold text-neutral-300">Import layout to {device.name}</h2>
		<p class="mt-1 text-sm text-neutral-400">
			From {preview.source_device.name || "a deck"}{exported ? `, exported ${exported}` : ""}{preview.app_version ? ` (AI Dock ${preview.app_version})` : ""}.
		</p>

		<h3 class="mt-4 font-semibold text-neutral-300">{preview.profiles.length == 1 ? "1 profile" : `${preview.profiles.length} profiles`}</h3>
		<ul class="mt-1 text-neutral-400">
			{#each preview.profiles as profile}
				<li class="py-0.5">
					{displayName(profile.id)}
					{#if profile.id == preview.selected_profile}<span class="ml-1 text-xs text-neutral-500">(shown after import)</span>{/if}
					{#if profile.exists}<span class="ml-1 px-1.5 text-xs rounded bg-amber-900 text-amber-200">already on this deck</span>{/if}
				</li>
			{/each}
		</ul>

		{#if warnings.length}
			<ul class="mt-4 space-y-1 text-sm text-amber-300">
				{#each warnings as warning}
					<li>⚠ {warning}</li>
				{/each}
			</ul>
		{/if}

		<div class="mt-5 flex flex-row flex-wrap gap-2">
			{#if clashing.length}
				<button
					class="px-4 py-2 text-neutral-100 bg-red-800 hover:bg-red-700 rounded-lg disabled:opacity-50"
					disabled={busy}
					on:click={() => importLayout(true)}
				>
					Replace {clashing.length == 1 ? `"${displayName(clashing[0].id)}"` : `${clashing.length} profiles`}
				</button>
				<button
					class="px-4 py-2 text-neutral-300 bg-neutral-900 hover:bg-neutral-700 border border-neutral-600 rounded-lg disabled:opacity-50"
					disabled={busy}
					on:click={() => importLayout(false)}
				>
					Keep both ({clashing.map((p) => `"${displayName(p.keep_both_id)}"`).join(", ")})
				</button>
			{:else}
				<button
					class="px-4 py-2 text-neutral-100 bg-blue-700 hover:bg-blue-600 rounded-lg disabled:opacity-50"
					disabled={busy}
					on:click={() => importLayout(false)}>Import</button
				>
			{/if}
			<button class="px-4 py-2 text-neutral-400 hover:text-neutral-200" on:click={() => (preview = null)}>Cancel</button>
		</div>
		<p class="mt-3 text-xs text-neutral-500">
			Layout files hold your key settings as-is (folders, prompts, session names). Share them only with people you'd show your deck to.
		</p>
	{/if}
</Popup>
