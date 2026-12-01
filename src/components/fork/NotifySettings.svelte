<!-- fork: deck notification settings (sound, volume, which events, per project, how they show, how long).
     Lives in the Claude plugin (notify.rs, %LOCALAPPDATA%\aideck\notify.json); read via fork_notify, saved via
     fork_feed_act notify_set. Opened from Mission Control's "Notifications" button. -->
<script lang="ts">
	import type { EventId, NotifySettings } from "$lib/fork/notifySettings";

	import Bell from "phosphor-svelte/lib/Bell";
	import Play from "phosphor-svelte/lib/Play";
	import X from "phosphor-svelte/lib/X";

	import { DURATIONS, EVENTS, MODES, normalize, projectMuted, SOUNDS, STYLES, summary, toggleProject } from "$lib/fork/notifySettings";

	import { invoke } from "@tauri-apps/api/core";
	import { open } from "@tauri-apps/plugin-dialog";
	import { createEventDispatcher, onDestroy, onMount } from "svelte";

	const dispatch = createEventDispatcher<{ close: void }>();

	let settings: NotifySettings | null = null;
	let projects: string[] = [];
	let error = "";
	let saved = "";

	onMount(async () => {
		try {
			const reply = await invoke<{ settings: unknown; projects?: string[] }>("fork_notify");
			settings = normalize(reply.settings);
			projects = reply.projects ?? [];
		} catch (e) {
			error = String(e).includes("404") ? "The Claude plugin is older than this app. Restart the app to update it." : "The Claude plugin isn't running.";
		}
	});

	let timer: ReturnType<typeof setTimeout> | null = null;
	onDestroy(() => {
		if (timer) {
			clearTimeout(timer);
			void save();
		}
	});

	async function save() {
		timer = null;
		if (!settings) return;
		try {
			await invoke("fork_feed_act", { action: { action: "notify_set", settings } });
			saved = "Saved";
			error = "";
		} catch (e) {
			error = `Couldn't save: ${e}`;
		}
	}

	/** Apply a change and save shortly after (sliders send many). */
	function change(next: NotifySettings) {
		settings = next;
		saved = "";
		if (timer) clearTimeout(timer);
		timer = setTimeout(save, 300);
	}

	function setRule(id: EventId, key: "show" | "sound", value: boolean) {
		if (!settings) return;
		change({ ...settings, events: { ...settings.events, [id]: { ...settings.events[id], [key]: value } } });
	}

	async function test() {
		if (settings) await invoke("fork_feed_act", { action: { action: "notify_test", settings } }).catch((e) => (error = String(e)));
	}

	async function pickWav() {
		if (!settings) return;
		const path = await open({ multiple: false, filters: [{ name: "WAV sound", extensions: ["wav"] }] });
		if (typeof path == "string") change({ ...settings, sound: "custom", custom_path: path });
	}

	let newProject = "";
	$: allProjects = settings ? [...new Set([...projects, ...settings.muted_projects])].sort((a, b) => a.localeCompare(b)) : [];
</script>

<div
	class="fixed inset-0 z-40 flex justify-end bg-black/50 backdrop-blur-[2px]"
	role="presentation"
	on:click|self={() => dispatch("close")}
	on:keydown={(e) => e.key == "Escape" && dispatch("close")}
>
	<div
		class="ad-sheet flex h-full w-[28rem] max-w-full flex-col gap-5 overflow-y-auto rounded-none border-y-0 border-r-0 p-5 text-[13px] text-neutral-200"
		role="dialog"
		aria-label="Notifications"
	>
		<div class="flex items-center gap-2">
			<Bell size="18" />
			<h2 class="ad-h1 text-lg!">Deck notifications</h2>
			<span class="ad-mono ml-auto text-[11px] text-neutral-500">{saved}</span>
			<button class="ad-icon-btn" title="Close" on:click={() => dispatch("close")}><X size="16" /></button>
		</div>

		{#if error}
			<p class="ad-banner ad-banner--warn p-3 text-amber-200">{error}</p>
		{/if}

		{#if settings}
			<p class="text-neutral-400">{summary(settings)}</p>

			<section class="flex flex-col gap-2">
				<h3 class="ad-label">Mode</h3>
				<div class="ad-seg self-start">
					{#each MODES as [id, label]}
						<button class="ad-seg-item" aria-pressed={settings.mode == id} on:click={() => settings && change({ ...settings, mode: id })}>{label}</button>
					{/each}
				</div>
				<p class="text-xs text-neutral-500">Same as the deck's Notifications key: tap it to mute, hold it to cycle.</p>
			</section>

			<section class="flex flex-col gap-2">
				<h3 class="ad-label">Sound</h3>
				<div class="flex items-center gap-2">
					<select
						class="ad-input grow"
						value={settings.sound}
						on:change={(e) => settings && change({ ...settings, sound: normalize({ ...settings, sound: e.currentTarget.value }).sound })}
					>
						{#each SOUNDS as [id, label]}<option value={id}>{label}</option>{/each}
					</select>
					<button class="ad-btn" disabled={settings.sound == "off" || settings.volume == 0} on:click={test}><Play size="12" /> Test</button>
				</div>
				{#if settings.sound == "custom"}
					<div class="flex items-center gap-2">
						<span class="grow truncate text-neutral-400" title={settings.custom_path}>{settings.custom_path || "No file picked (plays the chime)"}</span>
						<button class="ad-btn" on:click={pickWav}>Pick .wav…</button>
					</div>
				{/if}
				<label class="flex items-center gap-3">
					<span class="w-14 text-neutral-400">Volume</span>
					<input
						type="range"
						min="0"
						max="100"
						step="5"
						class="grow"
						disabled={settings.sound == "off"}
						value={settings.volume}
						on:input={(e) => settings && change({ ...settings, volume: Number(e.currentTarget.value) })}
					/>
					<span class="w-10 text-right tabular-nums">{settings.volume}%</span>
				</label>
				{#if settings.sound == "system"}
					<p class="text-xs text-neutral-500">Windows' own sound plays at Windows' volume.</p>
				{/if}
				<label class="flex items-center gap-2">
					<input
						type="checkbox"
						checked={settings.quiet_when_focused}
						on:change={(e) => settings && change({ ...settings, quiet_when_focused: e.currentTarget.checked })}
					/>
					No sound while the Claude app is in front
				</label>
			</section>

			<section class="flex flex-col gap-2">
				<h3 class="ad-label">What notifies</h3>
				<div class="grid grid-cols-[1fr_auto_auto] items-center gap-x-4 gap-y-1.5">
					<span></span><span class="text-xs text-neutral-400">Show</span><span class="text-xs text-neutral-400">Sound</span>
					{#each EVENTS as [id, label, hint]}
						<span class:opacity-50={settings.mode == "needs_you" && id != "session_waiting" && id != "project_needs_you"}>
							{label}<br /><span class="text-xs text-neutral-500">{hint}</span>
						</span>
						<input
							type="checkbox"
							class="justify-self-center"
							checked={settings.events[id].show}
							on:change={(e) => setRule(id, "show", e.currentTarget.checked)}
						/>
						<input
							type="checkbox"
							class="justify-self-center"
							checked={settings.events[id].sound}
							on:change={(e) => setRule(id, "sound", e.currentTarget.checked)}
						/>
					{/each}
				</div>
			</section>

			<section class="flex flex-col gap-2">
				<h3 class="ad-label">How it shows on the deck</h3>
				{#each STYLES as [id, label, hint]}
					<label class="flex items-start gap-2">
						<input type="radio" name="style" class="mt-1" checked={settings.style == id} on:change={() => settings && change({ ...settings, style: id })} />
						<span>{label}<br /><span class="text-xs text-neutral-500">{hint}</span></span>
					</label>
				{/each}
				<label class="flex items-center gap-3">
					<span class="text-neutral-400">Lasts</span>
					<select
						class="ad-input disabled:opacity-40"
						disabled={settings.style == "badge"}
						value={settings.duration_secs}
						on:change={(e) => settings && change({ ...settings, duration_secs: Number(e.currentTarget.value) })}
					>
						{#each DURATIONS as [secs, label]}<option value={secs}>{label}</option>{/each}
					</select>
					{#if settings.style == "badge"}<span class="text-xs text-neutral-500">A badge stays until you look.</span>{/if}
				</label>
				<p class="text-xs text-neutral-500">Flash and badge need the session's key, or the project's key / Project Replies key, on the deck.</p>
			</section>

			<section class="flex flex-col gap-2">
				<h3 class="ad-label">Mute projects</h3>
				{#if allProjects.length == 0}
					<p class="text-neutral-500">No projects seen yet.</p>
				{/if}
				{#each allProjects as project}
					<label class="flex items-center gap-2">
						<input type="checkbox" checked={!projectMuted(settings, project)} on:change={() => settings && change(toggleProject(settings, project))} />
						<span class:line-through={projectMuted(settings, project)} class:text-neutral-500={projectMuted(settings, project)}>{project}</span>
					</label>
				{/each}
				<form
					class="flex gap-2"
					on:submit|preventDefault={() => {
						if (settings && newProject.trim() && !projectMuted(settings, newProject)) change(toggleProject(settings, newProject));
						newProject = "";
					}}
				>
					<input class="ad-input grow" placeholder="Mute another project by name" bind:value={newProject} />
					<button class="ad-btn">Mute</button>
				</form>
				<p class="text-xs text-neutral-500">Unticked projects never notify. Names are the session's folder or the Claude project's name.</p>
			</section>
		{:else if !error}
			<p class="text-neutral-500">Loading…</p>
		{/if}
	</div>
</div>
