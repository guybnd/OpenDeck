<!-- fork: always-on-top approval popup (redesign C). The app shows this window in the corner of the screen
     when Claude holds a permission prompt and the main window isn't in front (src-tauri/src/fork/companion.rs). -->
<script lang="ts">
	import { act, feedState, startFeed } from "$lib/fork/feedStore";
	import { duration } from "$lib/fork/missionControl";

	import { invoke } from "@tauri-apps/api/core";
	import { onDestroy, onMount } from "svelte";

	const RISK: Record<string, string> = {
		read: "text-sky-300 bg-sky-500/10",
		edit: "text-violet-300 bg-violet-500/10",
		shell: "text-amber-300 bg-amber-500/10",
		destructive: "text-red-300 bg-red-500/15",
		tool: "text-neutral-300 bg-neutral-500/15",
	};

	$: feed = $feedState.feed;
	$: pending = feed?.pending ?? [];
	$: prompt = pending[0];
	$: session = prompt ? feed?.sessions.find((s) => s.id == prompt.session_id) : undefined;

	let sending = false;
	async function decide(action: "allow" | "always" | "deny") {
		if (!prompt || sending) return;
		sending = true;
		await act({ action, id: prompt.id });
		sending = false;
	}

	function later() {
		invoke("fork_popup_hide");
	}

	function open() {
		if (prompt) act({ action: "open", session: prompt.session_id });
		later();
	}

	// Keyboard: A allow, D deny, Esc later.
	function key(event: KeyboardEvent) {
		if (event.key == "Escape") later();
		else if (event.key == "a" || event.key == "A") decide("allow");
		else if (event.key == "d" || event.key == "D") decide("deny");
	}

	let stop: (() => void) | null = null;
	onMount(() => (stop = startFeed()));
	onDestroy(() => stop?.());
</script>

<svelte:window on:keydown={key} />

<div
	class="ad-ground flex h-screen flex-col gap-2.5 overflow-hidden border p-3.5 {prompt
		? 'border-amber-400/45'
		: 'border-white/10'} text-neutral-200 shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] select-none"
>
	{#if prompt}
		<div class="flex items-center gap-2 text-xs">
			<span class="ad-dot ad-dot--warn ad-dot--live"></span>
			<span class="ad-risk shrink-0 {RISK[prompt.risk] ?? RISK.tool}">{prompt.risk}</span>
			<span class="truncate font-semibold text-neutral-100">{session?.name ?? "Claude"}</span>
			<span class="truncate text-neutral-400">wants to use {prompt.tool}</span>
			<span class="ad-mono ml-auto shrink-0 text-[11px] tabular-nums text-neutral-500" title="Then Claude asks in the app as usual"
				>{duration(prompt.left_ms)}</span
			>
		</div>
		<div class="flex min-h-0 grow items-stretch">
			<code class="ad-inset line-clamp-4 grow wrap-anywhere px-2.5 py-2 font-mono text-[13px] text-neutral-50">{prompt.detail}</code>
		</div>
		<div class="flex items-center gap-2">
			<button class="ad-btn ad-btn--ok" disabled={sending} on:click={() => decide("allow")}>Allow</button>
			{#if prompt.has_suggestions}
				<button class="ad-btn" disabled={sending} on:click={() => decide("always")}>Always</button>
			{/if}
			<button class="ad-btn ad-btn--danger" disabled={sending} on:click={() => decide("deny")}>Deny</button>
			<span class="ml-auto text-xs text-neutral-500">{pending.length > 1 ? `1 of ${pending.length}` : ""}</span>
			<button class="ad-btn ad-btn--ghost" on:click={open}>Open</button>
			<button class="ad-btn ad-btn--ghost" on:click={later} title="Esc">Later</button>
		</div>
	{:else}
		<div class="flex grow items-center justify-center text-sm text-neutral-500">All answered.</div>
	{/if}
</div>
