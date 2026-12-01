<!-- fork: Mission Control, the app's home tab. A live board of Claude Code sessions (state, timers, held
     permission prompts you can answer here), a welcome-back digest, plan usage, recent activity and a deck mirror.
     Data: $lib/fork/feedStore (the Claude plugin's feed, proxied by src-tauri/src/fork/feed.rs). -->
<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Digest } from "$lib/fork/missionControl";
	import type { Profile } from "$lib/Profile";

	import Plus from "phosphor-svelte/lib/Plus";
	import X from "phosphor-svelte/lib/X";
	import Bell from "phosphor-svelte/lib/Bell";
	import DeckMirror from "./DeckMirror.svelte";
	import NotifySettings from "./NotifySettings.svelte";
	import SessionCard from "./SessionCard.svelte";

	import { act, feedState, liveUsage, newSession, setBoardShown, startFeed, watching } from "$lib/fork/feedStore";
	import { AWAY_MS, boardOrder, counts, groups, describeEvent, digest, duration, shownEvents, tokens, usageTone } from "$lib/fork/missionControl";

	import { onDestroy, onMount } from "svelte";

	export let device: DeviceInfo | undefined;
	export let profile: Profile | undefined;
	/** Mission Control is the tab on screen. */
	export let shown = true;

	const LAST_ACTIVE = "aidock.lastActive";
	const read = (): number => {
		try {
			return Number(localStorage.getItem(LAST_ACTIVE)) || 0;
		} catch {
			return 0;
		}
	};
	const write = (t: number) => {
		try {
			localStorage.setItem(LAST_ACTIVE, String(t));
		} catch {
			// Storage blocked: the digest just won't survive a restart.
		}
	};

	let lastActive = read();
	/** When the current "away" stretch started; null while you're here. */
	let awaySince: number | null = lastActive || null;
	let welcome: Digest | null = null;
	let dismissedAt = 0;

	$: feed = $feedState.feed;
	$: sessions = feed ? boardOrder(feed.sessions) : [];
	$: board = groups(sessions);
	$: sections = [
		{ title: "Needs you", list: board.needsYou, tone: "text-amber-300" },
		{ title: "Working", list: board.working, tone: "text-sky-300" },
		{ title: "Done", list: board.done, tone: "text-emerald-300" },
	];
	let earlierOpen = false;
	$: tally = counts(sessions);
	$: pendingFor = (id: string) => feed?.pending.find((p) => p.session_id == id);
	$: recent = shownEvents($feedState.events).reverse().slice(0, 40);
	// The app's plan % only leads while it's fresh; a days-old number misleads.
	$: planFresh = !!feed?.usage && !feed.usage.stale && (feed.usage.five_hour != null || feed.usage.week != null);
	$: blockPct = $liveUsage?.block
		? Math.min(100, Math.max(0, ((Date.now() - $liveUsage.block.startMs) / ($liveUsage.block.endMs - $liveUsage.block.startMs)) * 100))
		: 0;

	const MIRROR_OPEN = "aidock.mirrorOpen";
	let mirrorOpen = (() => {
		try {
			return localStorage.getItem(MIRROR_OPEN) == "1";
		} catch {
			return false;
		}
	})();
	function saveMirror(open: boolean) {
		try {
			localStorage.setItem(MIRROR_OPEN, open ? "1" : "0");
		} catch {
			// Per-viewer convenience only.
		}
	}
	$: saveMirror(mirrorOpen);

	// You're here when the window is focused on this tab. Leaving starts an away stretch; coming back
	// after AWAY_MS shows what happened in between.
	function tickPresence() {
		// Wait for the first feed, or a welcome back would be lost before there's anything to show.
		if ($feedState.status != "ok") return;
		const now = Date.now();
		if (shown && watching()) {
			if (awaySince && now - awaySince >= AWAY_MS) {
				const d = digest($feedState.events, feed?.sessions ?? [], Math.max(awaySince, dismissedAt), now);
				if (d) welcome = d;
			}
			awaySince = null;
			lastActive = now;
			write(now);
		} else if (!awaySince) {
			awaySince = lastActive || now;
		}
	}

	$: setBoardShown(shown);
	$: if ($feedState) tickPresence();

	function clock(t: number): string {
		return new Date(t + $feedState.skew).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
	}

	const KIND_DOT: Record<string, string> = {
		waiting: "bg-amber-400",
		done: "bg-emerald-400",
		prompt: "bg-sky-400",
		allowed: "bg-emerald-600",
		always: "bg-emerald-600",
		denied: "bg-red-500",
		failed: "bg-red-500",
		ended: "bg-neutral-600",
	};

	const money = (usd: number) => "$" + (usd < 10 ? usd.toFixed(2) : String(Math.round(usd)));

	const TONE = { ok: "bg-sky-500", warn: "bg-amber-500", high: "bg-red-500" };

	let stop: (() => void) | null = null;
	onMount(() => {
		stop = startFeed();
		window.addEventListener("focus", tickPresence);
		window.addEventListener("blur", tickPresence);
		document.addEventListener("visibilitychange", tickPresence);
	});
	onDestroy(() => {
		stop?.();
		window.removeEventListener("focus", tickPresence);
		window.removeEventListener("blur", tickPresence);
		document.removeEventListener("visibilitychange", tickPresence);
	});

	let notifyOpen = false;

	let installing = false;
	async function installHooks() {
		installing = true;
		await act({ action: "install_hooks" });
		installing = false;
	}

	function openFirst() {
		const first = welcome?.rows.find((r) => r.state == "waiting" || r.state == "done");
		if (first) act({ action: "open", session: first.session });
	}
</script>

<div class="flex h-full min-h-0 flex-row gap-4 overflow-hidden p-4 text-neutral-200">
	<!-- Board -->
	<section class="flex min-w-0 grow flex-col gap-3 overflow-y-auto pr-1">
		<div class="flex flex-wrap items-center gap-x-4 gap-y-2">
			<h2 class="text-lg font-semibold">Sessions</h2>
			<span class="text-sm text-neutral-400">
				{sessions.length} live
				{#if tally.waiting}<span class="text-amber-300"> · {tally.waiting} need{tally.waiting == 1 ? "s" : ""} you</span>{/if}
				{#if tally.working}
					· {tally.working} working{/if}
				{#if tally.done}<span class="text-emerald-300"> · {tally.done} done</span>{/if}
			</span>
			<!-- fork: deck notification settings -->
			<button
				class="ml-auto inline-flex items-center gap-1 rounded-lg border border-neutral-600 px-2.5 py-1 text-sm hover:bg-neutral-700"
				title="Sound, volume, which events notify and how they show on the deck"
				on:click={() => (notifyOpen = true)}
			>
				<Bell size="14" /> Notifications
			</button>
			<button
				class="inline-flex items-center gap-1 rounded-lg border border-neutral-600 bg-neutral-700 px-2.5 py-1 text-sm hover:bg-neutral-600"
				on:click={() => newSession()}
			>
				<Plus size="14" /> New session
			</button>
		</div>

		{#if welcome}
			<div class="rounded-xl border border-sky-700/60 bg-sky-950/40 p-4">
				<div class="flex items-start gap-3">
					<div class="grow">
						<h3 class="font-semibold">Welcome back. You were away {duration(welcome.awayMs)}.</h3>
						<p class="text-sm text-neutral-300">
							{welcome.needsYou} need{welcome.needsYou == 1 ? "s" : ""} you · {welcome.finished} finished · {welcome.answered} prompt{welcome.answered == 1
								? ""
								: "s"} answered on the deck or here · {welcome.prompts} sent
						</p>
					</div>
					<button
						class="rounded p-1 text-neutral-400 hover:bg-neutral-700"
						title="Dismiss"
						on:click={() => {
							dismissedAt = Date.now();
							welcome = null;
						}}><X size="16" /></button
					>
				</div>
				<ul class="mt-2 flex flex-col gap-1 text-sm">
					{#each welcome.rows.slice(0, 6) as row (row.session)}
						<li class="flex items-center gap-2">
							<span
								class="h-2 w-2 shrink-0 rounded-full {KIND_DOT[row.state == 'ended' ? 'ended' : row.state == 'working' ? 'prompt' : row.state] ??
									'bg-neutral-500'}"
							></span>
							<span class="truncate font-medium">{row.name}</span>
							<span class="truncate text-neutral-400">{describeEvent(row.last)}</span>
							{#if row.state != "ended"}
								<button class="ml-auto shrink-0 text-sky-300 hover:underline" on:click={() => act({ action: "open", session: row.session })}>Open</button>
							{/if}
						</li>
					{/each}
				</ul>
				{#if welcome.needsYou || welcome.rows.some((r) => r.state == "done")}
					<button class="mt-3 rounded-lg bg-sky-600 px-3 py-1 text-sm text-white hover:bg-sky-500" on:click={openFirst}>Start with the first one</button>
				{/if}
			</div>
		{/if}

		{#if $feedState.status == "offline"}
			<div class="rounded-xl border border-neutral-700 p-6 text-center text-sm text-neutral-400">
				The Claude plugin isn't running yet. It starts with the app; if this stays, check Plugins.
			</div>
		{:else if $feedState.status == "old"}
			<div class="rounded-xl border border-neutral-700 p-6 text-center text-sm text-neutral-400">
				The installed Claude plugin is older than this app. Restart the app to update it.
			</div>
		{:else if feed && !feed.hooks_installed}
			<div class="rounded-xl border border-amber-700/60 bg-amber-950/30 p-4 text-sm">
				<p class="mb-2">Claude Code hooks aren't installed, so sessions can't report here.</p>
				<button class="rounded-lg bg-amber-600 px-3 py-1 text-white hover:bg-amber-500" disabled={installing} on:click={installHooks}>
					{installing ? "Installing…" : "Install Claude hooks"}
				</button>
				<span class="ml-2 text-neutral-400">Backs up ~/.claude/settings.json first.</span>
			</div>
		{/if}

		{#if feed && sessions.length == 0 && feed.hooks_installed}
			<div class="rounded-xl border border-dashed border-neutral-700 p-8 text-center text-sm text-neutral-400">
				No live sessions. A session shows up here on its first prompt.
			</div>
		{/if}

		{#each sections as { title, list, tone } (title)}
			{#if list.length}
				<h3 class="mt-1 text-xs font-semibold uppercase tracking-wide {tone}">{title} · {list.length}</h3>
				<!-- Masonry columns: cards of different heights pack without holes. -->
				<div style="columns: 20rem; column-gap: 0.75rem;">
					{#each list as session (session.id)}
						<div class="mb-3 break-inside-avoid">
							<SessionCard {session} pending={pendingFor(session.id)} deckAnswers={feed?.deck_answers ?? false} />
						</div>
					{/each}
				</div>
			{/if}
		{/each}

		{#if board.earlier.length}
			<details class="rounded-xl border border-neutral-700/70 bg-neutral-800/40 px-4 py-2" bind:open={earlierOpen}>
				<summary class="cursor-pointer select-none text-xs font-semibold uppercase tracking-wide text-neutral-400">
					Earlier · {board.earlier.length} finished or idle
				</summary>
				<ul class="mt-1 divide-y divide-neutral-700/60">
					{#each board.earlier as session (session.id)}
						<SessionCard {session} pending={undefined} compact />
					{/each}
				</ul>
			</details>
		{/if}
	</section>

	<!-- Side panel -->
	<aside class="flex w-80 shrink-0 flex-col gap-4 overflow-y-auto overflow-x-hidden">
		<div class="rounded-xl border border-neutral-700 bg-neutral-800/50 p-3">
			<h3 class="mb-2 text-xs font-semibold uppercase tracking-wide text-neutral-400">Usage</h3>
			{#if planFresh && feed?.usage}
				{#each [["5-hour", feed.usage.five_hour], ["Weekly", feed.usage.week]] as [label, pct]}
					{#if pct != null}
						<div class="mb-2">
							<div class="flex justify-between text-sm"><span>{label}</span><span class="tabular-nums">{pct}%</span></div>
							<div class="h-1.5 rounded bg-neutral-700">
								<div class="h-1.5 rounded {TONE[usageTone(Number(pct))]}" style="width: {pct}%"></div>
							</div>
						</div>
					{/if}
				{/each}
			{/if}
			{#if $liveUsage}
				{#if $liveUsage.block}
					<div class="mb-2">
						<div class="flex justify-between text-sm">
							<span>This 5-hour window</span><span class="tabular-nums">{money($liveUsage.block.costUsd)}</span>
						</div>
						<div class="h-1.5 rounded bg-neutral-700" title="Time through the window">
							<div class="h-1.5 rounded bg-sky-500" style="width: {blockPct}%"></div>
						</div>
						<div class="mt-1 flex justify-between text-xs text-neutral-400">
							<span class="tabular-nums">{tokens($liveUsage.block.totalTokens)}</span>
							<span class="tabular-nums">resets in {duration($liveUsage.block.endMs - Date.now())}</span>
						</div>
					</div>
				{:else}
					<p class="mb-2 text-sm text-neutral-400">No Claude Code use in the last 5 hours.</p>
				{/if}
				<div class="flex justify-between text-sm text-neutral-300">
					<span>Today</span><span class="tabular-nums">{money($liveUsage.today.costUsd)} · {tokens($liveUsage.today.totalTokens)}</span>
				</div>
				<div class="flex justify-between text-sm text-neutral-400">
					<span>Last 7 days</span><span class="tabular-nums">{money($liveUsage.week.costUsd)} · {tokens($liveUsage.week.totalTokens)}</span>
				</div>
			{:else if !planFresh}
				<p class="text-sm text-neutral-500">No usage yet.</p>
			{/if}
			<p class="mt-2 text-xs text-neutral-500">
				{#if $liveUsage}Live from local Claude Code logs (cost at API list price).{/if}
				{#if planFresh && feed?.usage}Plan % from the Claude app, {duration(feed.now_ms - feed.usage.at_ms)} ago.{/if}
			</p>
		</div>

		<div class="flex min-h-40 flex-col rounded-xl border border-neutral-700 bg-neutral-800/50 p-3">
			<h3 class="mb-2 text-xs font-semibold uppercase tracking-wide text-neutral-400">Activity</h3>
			{#if recent.length == 0}
				<p class="text-sm text-neutral-500">Nothing yet.</p>
			{/if}
			<ul class="flex flex-col gap-1.5 text-sm">
				{#each recent as e (e.t + e.session + e.kind + e.text)}
					<li class="flex gap-2">
						<span class="w-11 shrink-0 tabular-nums text-xs leading-5 text-neutral-500">{clock(e.t)}</span>
						<span class="mt-1.5 h-2 w-2 shrink-0 rounded-full {KIND_DOT[e.kind] ?? 'bg-neutral-500'}"></span>
						<span class="line-clamp-3 min-w-0 break-words">
							<span class="font-medium">{e.name}</span>
							<span class="text-neutral-400">{describeEvent(e)}</span>
						</span>
					</li>
				{/each}
			</ul>
		</div>

		{#if device && profile}
			<details class="rounded-xl border border-neutral-700 bg-neutral-800/50 p-3" bind:open={mirrorOpen}>
				<summary class="cursor-pointer select-none text-xs font-semibold uppercase tracking-wide text-neutral-400">Your deck, live</summary>
				<div class="mt-2 overflow-hidden"><DeckMirror {device} {profile} width={280} /></div>
			</details>
		{/if}
	</aside>
</div>

{#if notifyOpen}
	<NotifySettings on:close={() => (notifyOpen = false)} />
{/if}
