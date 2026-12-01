<!-- fork: tray panel (redesign C). Opens next to the tray icon on a left click (src-tauri/src/fork/companion.rs):
     live sessions, the oldest held prompt, usage, and shortcuts into the main window. -->
<script lang="ts">
	import { act, feedState, liveUsage, startFeed } from "$lib/fork/feedStore";
	import { boardOrder, counts, duration, timerLabel } from "$lib/fork/missionControl";

	import Logo from "../../components/fork/Logo.svelte";

	import { invoke } from "@tauri-apps/api/core";
	import { onDestroy, onMount } from "svelte";

	const DOT: Record<string, string> = { waiting: "ad-dot--warn ad-dot--live", working: "ad-dot--info", done: "ad-dot--ok", idle: "" };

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

<div class="ad-ground flex h-screen flex-col overflow-hidden border border-white/10 text-neutral-200 select-none">
	<header class="flex items-center gap-2 border-b border-white/5 px-3.5 py-3">
		<Logo size={18} />
		<span class="ad-wordmark mr-1">AI Dock</span>
		<span class="ad-pill">{$feedState.status == "offline" ? "Claude plugin offline" : `${sessions.length} live`}</span>
		{#if tally.waiting}<span class="ad-pill text-amber-200"
				><span class="ad-dot ad-dot--warn"></span>{tally.waiting} need{tally.waiting == 1 ? "s" : ""} you</span
			>{/if}
	</header>

	{#if prompt}
		<div class="ad-card ad-card--need m-2.5 p-3">
			<p class="truncate text-[12px] text-neutral-400">
				<span class="font-semibold text-neutral-100">{promptSession?.name ?? "Claude"}</span> wants to use {prompt.tool}
			</p>
			<code class="my-2 line-clamp-2 block break-all font-mono text-[12px] text-neutral-50">{prompt.detail}</code>
			<div class="flex gap-1.5">
				<button class="ad-btn ad-btn--sm ad-btn--ok" on:click={() => act({ action: "allow", id: prompt.id })}>Allow</button>
				{#if prompt.has_suggestions}
					<button class="ad-btn ad-btn--sm" on:click={() => act({ action: "always", id: prompt.id })}>Always</button>
				{/if}
				<button class="ad-btn ad-btn--sm ad-btn--danger" on:click={() => act({ action: "deny", id: prompt.id })}>Deny</button>
			</div>
		</div>
	{/if}

	<ul class="min-h-0 grow overflow-y-auto px-1.5 py-1.5">
		{#each sessions.filter((s) => s.id != prompt?.session_id) as s (s.id)}<!-- the prompt card above already shows that one -->
			<li>
				<button
					class="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors hover:bg-white/5"
					on:click={() => open(s.id)}
					title="Open in Claude"
				>
					<span class="ad-dot {DOT[s.state]}"></span>
					<span class="min-w-0 grow">
						<span class="block truncate text-[13px] font-medium text-neutral-100">{s.name}</span>
						<span class="ad-mono block truncate text-[11px] text-neutral-500">{s.activity ?? s.project}</span>
					</span>
					<span class="ad-mono shrink-0 text-[11px] tabular-nums text-neutral-500">{timerLabel(s)}</span>
				</button>
			</li>
		{:else}
			<li class="px-2 py-6 text-center text-sm text-neutral-500">No live sessions.</li>
		{/each}
	</ul>

	<div class="ad-mono border-t border-white/5 px-3.5 py-2 text-[11px] text-neutral-500">
		{#if feed?.usage}
			{[feed.usage.five_hour != null ? `5h ${feed.usage.five_hour}%` : "", feed.usage.week != null ? `week ${feed.usage.week}%` : ""]
				.filter(Boolean)
				.join(" · ")}
		{/if}
		{#if $liveUsage?.block}
			{feed?.usage ? "·" : "5h window"} ${$liveUsage.block.costUsd < 10
				? $liveUsage.block.costUsd.toFixed(2)
				: Math.round($liveUsage.block.costUsd).toLocaleString("en-US")} · resets in
			{duration($liveUsage.block.endMs - Date.now())}
		{/if}
	</div>

	<footer class="flex items-center gap-2 border-t border-white/5 bg-black/20 px-3 py-2.5 text-sm">
		<button class="ad-btn ad-btn--sm ad-btn--primary" on:click={() => showMain("sessions")}>Open AI Dock</button>
		<button class="ad-btn ad-btn--sm ad-btn--ghost" on:click={() => showMain("deck")}>Edit deck…</button>
		<label class="ml-auto flex cursor-pointer items-center gap-1.5 text-xs text-neutral-400" title="Pop up Claude's permission prompts over other windows">
			<input type="checkbox" checked={popup} on:change={togglePopup} />
			Popup
		</label>
	</footer>
</div>
