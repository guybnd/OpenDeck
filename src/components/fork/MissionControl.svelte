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
	import { AWAY_MS, boardOrder, counts, groups, describeEvent, digest, duration, liveName, shownEvents, tokens, usageTone } from "$lib/fork/missionControl";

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

	// fork design system LED dots (theme.css).
	const KIND_DOT: Record<string, string> = {
		waiting: "ad-dot--warn",
		done: "ad-dot--ok",
		prompt: "ad-dot--info",
		allowed: "ad-dot--ok",
		always: "ad-dot--ok",
		denied: "ad-dot--danger",
		failed: "ad-dot--danger",
		ended: "",
	};

	const money = (usd: number) => "$" + (usd < 10 ? usd.toFixed(2) : Math.round(usd).toLocaleString("en-US"));

	const TONE = { ok: "", warn: "warn", high: "high" };
	// Segmented LED meter: 24 cells, lit up to pct.
	const LEDS = 24;
	const lit = (pct: number) => Math.round((Math.max(0, Math.min(100, pct)) / 100) * LEDS);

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

<div class="flex h-full min-h-0 flex-row gap-5 overflow-hidden px-6 pt-5 text-neutral-200">
	<!-- Board -->
	<section class="flex min-w-0 grow flex-col gap-4 overflow-y-auto pb-6 pr-1">
		<!-- Title + action on one row, status pills under it: stays tidy at the narrow default width. -->
		<div class="flex flex-col gap-2.5">
			<div class="flex items-center gap-3">
				<h2 class="ad-h1">Sessions</h2>
				<!-- fork: deck notification settings -->
				<button
					class="ad-btn ad-btn--ghost ml-auto"
					title="Sound, volume, which events notify and how they show on the deck"
					on:click={() => (notifyOpen = true)}
				>
					<Bell size="14" /> Notifications
				</button>
				<button class="ad-btn ad-btn--primary" on:click={() => newSession()}>
					<Plus size="14" weight="bold" /> New session
				</button>
			</div>
			<div class="flex flex-wrap items-center gap-2">
				{#if ![tally.waiting, tally.working, tally.done].includes(sessions.length)}<span class="ad-pill">{sessions.length} live</span>{/if}
				{#if tally.waiting}<span class="ad-pill text-amber-200"
						><span class="ad-dot ad-dot--warn"></span>{tally.waiting} need{tally.waiting == 1 ? "s" : ""} you</span
					>{/if}
				{#if tally.working}<span class="ad-pill"><span class="ad-dot ad-dot--info"></span>{tally.working} working</span>{/if}
				{#if tally.done}<span class="ad-pill"><span class="ad-dot ad-dot--ok"></span>{tally.done} done</span>{/if}
			</div>
		</div>

		{#if welcome}
			<div class="ad-banner p-4">
				<div class="flex items-start gap-3">
					<div class="grow">
						<h3 class="text-[15px] font-semibold tracking-[-0.01em] text-neutral-50">Welcome back. You were away {duration(welcome.awayMs)}.</h3>
						<p class="mt-0.5 text-[13px] text-neutral-400">
							{welcome.needsYou} need{welcome.needsYou == 1 ? "s" : ""} you · {welcome.finished} finished · {welcome.answered} prompt{welcome.answered == 1
								? ""
								: "s"} answered on the deck or here · {welcome.prompts} sent
						</p>
					</div>
					<button
						class="ad-icon-btn"
						title="Dismiss"
						on:click={() => {
							dismissedAt = Date.now();
							welcome = null;
						}}><X size="16" /></button
					>
				</div>
				<ul class="mt-3 flex flex-col gap-1.5 text-[13px]">
					{#each welcome.rows.slice(0, 6) as row (row.session)}
						<li class="flex items-center gap-2">
							<span class="ad-dot {KIND_DOT[row.state == 'ended' ? 'ended' : row.state == 'working' ? 'prompt' : row.state] ?? ''}"></span>
							<span class="truncate font-medium">{row.name}</span>
							<span class="truncate text-neutral-400">{describeEvent(row.last)}</span>
							{#if row.state != "ended"}
								<button class="ad-btn ad-btn--sm ad-btn--ghost ml-auto" on:click={() => act({ action: "open", session: row.session })}>Open</button>
							{/if}
						</li>
					{/each}
				</ul>
				{#if welcome.needsYou || welcome.rows.some((r) => r.state == "done")}
					<button class="ad-btn ad-btn--primary mt-3" on:click={openFirst}>Start with the first one</button>
				{/if}
			</div>
		{/if}

		{#if $feedState.status == "offline"}
			<div class="ad-empty p-8 text-sm">The Claude plugin isn't running yet. It starts with the app; if this stays, check Plugins.</div>
		{:else if $feedState.status == "old"}
			<div class="ad-empty p-8 text-sm">The installed Claude plugin is older than this app. Restart the app to update it.</div>
		{:else if feed && !feed.hooks_installed}
			<div class="ad-banner ad-banner--warn p-4 text-sm">
				<p class="mb-3 text-neutral-100">Claude Code hooks aren't installed, so sessions can't report here.</p>
				<button class="ad-btn ad-btn--warn" disabled={installing} on:click={installHooks}>
					{installing ? "Installing…" : "Install Claude hooks"}
				</button>
				<span class="ml-3 text-xs text-neutral-400">Backs up ~/.claude/settings.json first.</span>
			</div>
		{/if}

		{#if feed && sessions.length == 0 && feed.hooks_installed}
			<div class="ad-empty p-10 text-sm">No live sessions. A session shows up here on its first prompt.</div>
		{/if}

		{#each sections as { title, list, tone } (title)}
			{#if list.length}
				<h3 class="mt-1 flex items-center gap-2 text-[13px] font-semibold {tone}">
					{title}
				</h3>
				<!-- Masonry columns: cards of different heights pack without holes. -->
				<div style="columns: 20rem; column-gap: 0.875rem;">
					{#each list as session (session.id)}
						<!-- Prompts span the board: they are what you act on first. -->
						<div class="mb-3.5 break-inside-avoid" style:column-span={title == "Needs you" ? "all" : null}>
							<SessionCard {session} pending={pendingFor(session.id)} deckAnswers={feed?.deck_answers ?? false} />
						</div>
					{/each}
				</div>
			{/if}
		{/each}

		{#if board.earlier.length}
			<details class="ad-panel px-4 py-2.5" bind:open={earlierOpen}>
				<summary class="ad-label cursor-pointer select-none">
					Earlier · {board.earlier.length} finished or idle
				</summary>
				<ul class="mt-1.5 divide-y divide-white/5">
					{#each board.earlier as session (session.id)}
						<SessionCard {session} pending={undefined} compact />
					{/each}
				</ul>
			</details>
		{/if}
	</section>

	<!-- Side panel -->
	<aside class="flex w-80 shrink-0 flex-col gap-3.5 overflow-y-auto overflow-x-hidden pb-6">
		<div class="ad-panel shrink-0 p-4">
			<!-- Source note lives in the tooltip, not a caption line. -->
			<h3
				class="ad-label mb-3 cursor-help"
				title={[
					$liveUsage ? "Live from local Claude Code logs (cost at API list price)." : "",
					planFresh && feed?.usage ? `Plan % from the Claude app, ${duration(feed.now_ms - feed.usage.at_ms)} ago.` : "",
				]
					.filter(Boolean)
					.join(" ")}
			>
				Usage
			</h3>
			{#if planFresh && feed?.usage}
				{#each [["5-hour", feed.usage.five_hour], ["Weekly", feed.usage.week]] as [label, pct]}
					{#if pct != null}
						<div class="mb-3">
							<div class="mb-1.5 flex justify-between text-[13px]">
								<span class="text-neutral-400">{label}</span><span class="ad-mono tabular-nums">{pct}%</span>
							</div>
							<div class="ad-leds {TONE[usageTone(Number(pct))]}">
								{#each Array(LEDS) as _, i}<i class:on={i < lit(Number(pct))}></i>{/each}
							</div>
						</div>
					{/if}
				{/each}
			{/if}
			{#if $liveUsage}
				{#if $liveUsage.block}
					<div class="mb-3">
						<div class="mb-1 text-[12px] text-neutral-400">This 5-hour window</div>
						<div class="ad-big mb-3">{money($liveUsage.block.costUsd)}</div>
						<div class="ad-leds" title="Time through the window">
							{#each Array(LEDS) as _, i}<i class:on={i < lit(blockPct)}></i>{/each}
						</div>
						<div class="ad-mono mt-1.5 flex justify-between text-[11px] text-neutral-500">
							<span class="tabular-nums">{tokens($liveUsage.block.totalTokens)}</span>
							<span class="tabular-nums">resets in {duration($liveUsage.block.endMs - Date.now())}</span>
						</div>
					</div>
				{:else}
					<p class="mb-3 text-[13px] text-neutral-400">No Claude Code use in the last 5 hours.</p>
				{/if}
				<div class="flex justify-between border-t border-white/5 pt-2.5 text-[13px]">
					<span class="text-neutral-400">Today</span><span class="ad-mono text-[12px] tabular-nums text-neutral-100"
						>{money($liveUsage.today.costUsd)} · {tokens($liveUsage.today.totalTokens)}</span
					>
				</div>
				<div class="mt-1.5 flex justify-between text-[13px]">
					<span class="text-neutral-400">Last 7 days</span><span class="ad-mono text-[12px] tabular-nums text-neutral-100"
						>{money($liveUsage.week.costUsd)} · {tokens($liveUsage.week.totalTokens)}</span
					>
				</div>
			{:else if !planFresh}
				<p class="text-[13px] text-neutral-500">No usage yet.</p>
			{/if}
		</div>

		<!-- Activity takes the rest of the sidebar and scrolls inside; min height keeps it usable in short windows. -->
		<div class="ad-panel flex min-h-56 flex-1 flex-col p-4">
			<h3 class="ad-label mb-3">Activity</h3>
			{#if recent.length == 0}
				<p class="text-[13px] text-neutral-500">Nothing yet.</p>
			{/if}
			<ul class="-mr-2 flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto pr-2 text-[13px] leading-5">
				{#each recent as e (e.t + e.session + e.kind + e.text)}
					<li class="flex gap-2">
						<span class="ad-mono w-10 shrink-0 text-[11px] tabular-nums text-neutral-500">{clock(e.t)}</span>
						<span class="ad-dot mt-1.5 {KIND_DOT[e.kind] ?? ''}"></span>
						<span class="line-clamp-3 min-w-0 break-words">
							<span class="font-medium text-neutral-100">{liveName(e, feed?.sessions)}</span>
							<span class="text-neutral-400">{describeEvent(e)}</span>
						</span>
					</li>
				{/each}
			</ul>
		</div>

		{#if device && profile}
			<details class="ad-panel shrink-0 p-4" bind:open={mirrorOpen}>
				<summary class="ad-label cursor-pointer select-none">Your deck, live</summary>
				<div class="mt-3 overflow-hidden"><DeckMirror {device} {profile} width={280} /></div>
			</details>
		{/if}
	</aside>
</div>

{#if notifyOpen}
	<NotifySettings on:close={() => (notifyOpen = false)} />
{/if}
