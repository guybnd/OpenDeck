<!-- fork: native settings panel for AI Dock's own actions (redesign B), shown instead of the plugin's HTML
     property inspector. Talks to the plugin like an inspector would, through src-tauri/src/fork/inspector.rs. -->
<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { PanelKind, PttModel } from "$lib/fork/nativePanels";

	import { feedState } from "$lib/fork/feedStore";
	import { IDLE_MINUTES, launchSettings, modelStatus, pttSettings, sendTextSettings } from "$lib/fork/nativePanels";
	import { getWebserverUrl } from "$lib/ports";
	import { localisations } from "$lib/settings";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { onDestroy, onMount } from "svelte";

	export let instance: ActionInstance;
	export let kind: PanelKind;

	$: name = $localisations?.[instance.action.plugin]?.[instance.action.uuid]?.Name ?? instance.action.name;
	$: tooltip = $localisations?.[instance.action.plugin]?.[instance.action.uuid]?.Tooltip ?? instance.action.tooltip;

	// Saving is debounced while you type; the plugin gets didReceiveSettings like from its own inspector.
	let timer: ReturnType<typeof setTimeout> | null = null;
	function save(settings: any) {
		instance.settings = settings;
		if (timer) clearTimeout(timer);
		timer = setTimeout(() => invoke("fork_set_settings", { context: instance.context, settings }), 250);
	}
	const ask = (payload: any) => invoke("fork_send_to_plugin", { context: instance.context, payload });

	// Replies the plugin sends to its inspector.
	let reply: any = null;
	let unlisten: (() => void) | null = null;
	let poll: ReturnType<typeof setInterval> | null = null;
	onMount(async () => {
		unlisten = await listen<{ context: string; payload: any }>("fork://pi", ({ payload }) => {
			if (payload.context == instance.context) reply = { ...(reply ?? {}), ...payload.payload };
		});
		if (kind == "session") ask({ request: "status" });
		if (kind == "ptt") {
			ask({ request: "mics", model: ptt.model });
			ask({ request: "status", model: ptt.model });
			poll = setInterval(() => ask({ request: "status", model: ptt.model }), 1000);
		}
	});
	onDestroy(() => {
		unlisten?.();
		if (poll) clearInterval(poll);
		if (timer) clearTimeout(timer);
	});

	let launch = launchSettings(instance.settings);
	let sendText = sendTextSettings(instance.settings);
	let ptt = pttSettings(instance.settings);

	// Model and mic are shared by every push-to-talk key: take the plugin's values once it answers.
	let pttSynced = false;
	$: if (kind == "ptt" && reply?.model && !pttSynced) {
		pttSynced = true;
		ptt = { ...ptt, model: reply.model, mic: reply.mic ?? ptt.mic };
	}
	$: models = (reply?.models ?? []) as PttModel[];
	$: model = models.find((m) => m.id == ptt.model) ?? models[0];
	$: status = modelStatus(model);

	function savePtt() {
		save(ptt);
		ask({ request: "status", model: ptt.model });
	}

	const TONE = { ok: "text-emerald-400", warn: "text-amber-400", err: "text-red-400", info: "text-neutral-400" };
	const field = "w-full rounded-lg border border-neutral-600 bg-neutral-700 px-2 py-1 text-sm text-neutral-200";
	const button = "rounded-lg border border-neutral-600 bg-neutral-700 px-3 py-1 text-sm text-neutral-200 hover:bg-neutral-600";
</script>

<div class="flex flex-col gap-3 p-4 text-sm text-neutral-300">
	<header class="flex items-center gap-3">
		<img
			src={!instance.action.icon.startsWith("opendeck/") ? getWebserverUrl(instance.action.icon) : instance.action.icon.replace("opendeck", "")}
			alt=""
			class="h-10 w-10 rounded-lg border border-neutral-700"
		/>
		<div>
			<h3 class="font-semibold text-neutral-100">{name}</h3>
			{#if tooltip}<p class="text-xs text-neutral-400">{tooltip}</p>{/if}
		</div>
	</header>

	{#if kind == "launch"}
		<label class="flex flex-col gap-1">
			<span>Folder</span>
			<input class={field} bind:value={launch.folder} on:input={() => save(launch)} placeholder="E:\Git\aideck" spellcheck="false" />
		</label>
		<label class="flex flex-col gap-1">
			<span>Prompt</span>
			<textarea class={field} rows="3" bind:value={launch.prompt} on:input={() => save(launch)} placeholder="optional, e.g. review open PRs"></textarea>
		</label>
		<label class="flex items-center gap-2"><input type="checkbox" bind:checked={launch.send} on:change={() => save(launch)} /> Send the prompt right away</label
		>
		<p class="text-xs text-neutral-500">Opens a new Claude Code session in the Claude app, in this folder, with the prompt filled in.</p>
	{:else if kind == "sendtext"}
		<label class="flex flex-col gap-1">
			<span>Message</span>
			<textarea class={field} rows="4" bind:value={sendText.text} on:input={() => save(sendText)} placeholder="e.g. run the tests and fix what fails"
			></textarea>
		</label>
		<label class="flex items-center gap-2"
			><input type="checkbox" bind:checked={sendText.enter} on:change={() => save(sendText)} /> Press Enter after typing</label
		>
		<p class="text-xs text-neutral-500">Opens the selected session, then types this into Claude's message box. New lines become Shift+Enter.</p>
	{:else if kind == "session"}
		<div class="flex items-center gap-2">
			<span class="w-24">Claude hooks</span>
			<button class={button} on:click={() => ask({ request: "install" })}>Install</button>
			<button class={button} on:click={() => ask({ request: "uninstall" })}>Remove</button>
		</div>
		{#if reply?.error}
			<p class="text-red-400">{reply.error}</p>
		{:else if reply}
			<p class={reply.installed ? "text-emerald-400" : "text-amber-400"}>
				{reply.installed ? `Hooks installed. ${reply.sessions} session(s) seen since the app started.` : "Hooks not installed: keys can't see Claude Code yet."}
			</p>
			{#if reply.path}<p class="text-xs text-neutral-500">
					Edits <code class="break-all">{reply.path}</code>. A backup is saved next to it on every change.
				</p>{/if}
		{:else}
			<p class="text-neutral-500">Checking…</p>
		{/if}
		<div class="flex items-center gap-2">
			<span class="w-24">Deck MCP</span>
			<button class={button} on:click={() => ask({ request: "mcp-install" })}>Install</button>
			<button class={button} on:click={() => ask({ request: "mcp-uninstall" })}>Remove</button>
		</div>
		{#if reply}
			<p class={reply.mcpInstalled ? "text-emerald-400" : "text-amber-400"}>
				{reply.mcpInstalled ? "Deck MCP registered: new sessions get deck_notify and deck_ask." : "Deck MCP not registered: Claude can't message the deck yet."}
			</p>
		{/if}
		<p class="text-xs text-neutral-500">
			{$feedState.feed ? `${$feedState.feed.sessions.length} live session(s) now.` : ""} Session keys fill in reading order, oldest session first.
		</p>
	{:else if kind == "ptt"}
		<label class="flex flex-col gap-1">
			<span>Model <span class="text-xs text-neutral-500">(shared by all push-to-talk keys)</span></span>
			<select
				class={field}
				bind:value={ptt.model}
				on:change={() => {
					ptt.picked = true;
					savePtt();
				}}
			>
				{#each models as m}<option value={m.id}>{m.label}</option>{/each}
			</select>
		</label>
		<label class="flex flex-col gap-1">
			<span>Mic</span>
			<select class={field} bind:value={ptt.mic} on:change={savePtt}>
				<option value="">Windows default{reply?.defaultMic ? ` (${reply.defaultMic})` : ""}</option>
				{#each reply?.mics ?? [] as mic}<option value={mic}>{mic}</option>{/each}
				{#if ptt.mic && !(reply?.mics ?? []).includes(ptt.mic)}<option value={ptt.mic}>{ptt.mic} (not connected)</option>{/if}
			</select>
		</label>
		<label class="flex flex-col gap-1">
			<span>Send to</span>
			<select class={field} bind:value={ptt.target} on:change={savePtt}>
				<option value="auto">Selected Claude session (on the AI Dock page), else focused window</option>
				<option value="focused">Focused window</option>
			</select>
		</label>
		<label class="flex items-center gap-2"><input type="checkbox" bind:checked={ptt.enter} on:change={savePtt} /> Press Enter after (send right away)</label>
		<label class="flex items-center gap-2"><input type="checkbox" bind:checked={ptt.keep_mic} on:change={savePtt} /> Keep the mic open between presses</label>
		<label class="flex flex-col gap-1">
			<span>Free GPU memory after idle</span>
			<select class={field} bind:value={ptt.idle_unload} on:change={savePtt}>
				{#each IDLE_MINUTES as m}
					<option value={m}>{m == 0 ? "Never (keep the model loaded)" : `${m} min`}</option>
				{/each}
			</select>
		</label>
		<label class="flex flex-col gap-1">
			<span>Words</span>
			<textarea class={field} rows="2" bind:value={ptt.words} on:input={savePtt} placeholder="Names and terms it should spell right, e.g. Guy, Event Horizon"
			></textarea>
		</label>
		<div class="flex items-center gap-3">
			{#if model && !model.present}
				<button class={button} disabled={!!model.download?.running} on:click={() => ask({ request: "download", model: ptt.model })}>Download model</button>
			{/if}
			<span class={TONE[status.tone]}>{status.text}</span>
		</div>
		{#if reply?.dir}<p class="text-xs text-neutral-500">Speech never leaves this PC. Models are saved in <code class="break-all">{reply.dir}</code>.</p>{/if}
	{:else}
		<p class="text-neutral-500">Nothing to set for this action.</p>
	{/if}
</div>
