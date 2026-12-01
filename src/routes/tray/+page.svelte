<!-- fork: tray panel (redesign C). Opens next to the tray icon on a left click (src-tauri/src/fork/companion.rs):
     live sessions, the oldest held prompt, usage, and shortcuts into the main window. -->
<script lang="ts">
	import { act, feedState, liveUsage, startFeed } from "$lib/fork/feedStore";
	import { boardOrder, counts, duration, timerLabel } from "$lib/fork/missionControl";

	import { invoke } from "@tauri-apps/api/core";
	import { onDestroy, onMount } from "svelte";

	const DOT: Record<string, string> = { waiting: "bg-amber-400", working: "bg-sky-400", done: "bg-emerald-400", idle: "bg-neutral-500" };

	$: feed = $feedState.feed;
	$: sessions = feed ? boardOrder(feed.sessions) : [];
	$: tally = counts(sessions);
	$: prompt = feed?.pending[0];
	$: promptSession = prompt ? sessions.find((s) => s.id == prompt.session_id) : undefined;

	let popup = true;
	invoke<{ popup: boolean }>("fork_companion_get").then((c) => (popup = c.popup));

	function togglePopup() {
		popup = !popup;
		invoke("fork_companion_set", { popup });
	}

	const showMain = (tab: "sessions" | "deck") => invoke("fork_show_main", { tab });

	function open(id: string) {
		act({ action: "open", session: id });
	}

	let stop: (() => void) | null = null;
	onMount(() => (stop = startFeed()));
	onDestroy(() => stop?.());
</script>

<div class="flex h-screen flex-col overflow-hidden border border-neutral-700 bg-neutral-900 text-neutral-200 select-none">
	<header class="flex items-center gap-2 border-b border-neutral-800 px-3 py-2">
		<span class="text-sm font-semibold text-violet-400">AI Dock</span>
		<span class="text-xs text-neutral-400">{$feedState.status == "offline" ? "Claude plugin offline" : `${sessions.length} live`}</span>
		{#if tally.waiting}<span class="text-xs text-amber-300">{tally.waiting} need{tally.waiting == 1 ? "s" : ""} you</span>{/if}
	</header>

	{#if prompt}
		<div class="m-2 rounded-lg border border-amber-500/60 bg-neutral-800 p-2">
			<p class="truncate text-xs text-neutral-400">
				<span class="font-semibold text-neutral-100">{promptSession?.name ?? "Claude"}</span> wants to use {prompt.tool}
			</p>
			<code class="my-1 line-clamp-2 block break-all font-mono text-xs text-neutral-100">{prompt.detail}</code>
			<div class="flex gap-1.5">
				<button class="rounded bg-emerald-600 px-2 py-0.5 text-xs text-white hover:bg-emerald-500" on:click={() => act({ action: "allow", id: prompt.id })}
					>Allow</button
				>
				{#if prompt.has_suggestions}
					<button class="rounded bg-neutral-700 px-2 py-0.5 text-xs hover:bg-neutral-600" on:click={() => act({ action: "always", id: prompt.id })}
						>Always</button
					>
				{/if}
				<button class="rounded bg-neutral-700 px-2 py-0.5 text-xs hover:bg-red-600" on:click={() => act({ action: "deny", id: prompt.id })}>Deny</button>
			</div>
		</div>
	{/if}

	<ul class="min-h-0 grow overflow-y-auto px-1 py-1">
		{#each sessions as s (s.id)}
			<li>
				<button class="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left hover:bg-neutral-800" on:click={() => open(s.id)} title="Open in Claude">
					<span class="h-2 w-2 shrink-0 rounded-full {DOT[s.state]}"></span>
					<span class="min-w-0 grow">
						<span class="block truncate text-sm">{s.name}</span>
						<span class="block truncate text-xs text-neutral-500">{s.activity ?? s.project}</span>
					</span>
					<span class="shrink-0 text-xs tabular-nums text-neutral-500">{timerLabel(s)}</span>
				</button>
			</li>
		{:else}
			<li class="px-2 py-6 text-center text-sm text-neutral-500">No live sessions.</li>
		{/each}
	</ul>

	<div class="border-t border-neutral-800 px-3 py-2 text-xs text-neutral-400">
		{#if feed?.usage}
			5h {feed.usage.five_hour ?? "–"}% · week {feed.usage.week ?? "–"}%
		{/if}
		{#if $liveUsage?.block}
			· resets in {duration($liveUsage.block.endMs - Date.now())}
		{/if}
	</div>

	<footer class="flex items-center gap-2 border-t border-neutral-800 px-3 py-2 text-sm">
		<button class="rounded-lg bg-neutral-700 px-2.5 py-1 hover:bg-neutral-600" on:click={() => showMain("sessions")}>Open AI Dock</button>
		<button class="rounded-lg px-2 py-1 text-neutral-300 hover:bg-neutral-800" on:click={() => showMain("deck")}>Edit deck…</button>
		<label class="ml-auto flex cursor-pointer items-center gap-1.5 text-xs text-neutral-400" title="Pop up Claude's permission prompts over other windows">
			<input type="checkbox" checked={popup} on:change={togglePopup} />
			Popup
		</label>
	</footer>
</div>
