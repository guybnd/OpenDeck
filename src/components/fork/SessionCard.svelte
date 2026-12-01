<!-- fork: one live Claude Code session on the Mission Control board. Answers "what happened, do I need to act":
     needs you = the question or Allow/Deny; working = what it's doing; done = the start of Claude's last reply. -->
<script lang="ts">
	import type { FeedPending, FeedSession } from "$lib/fork/missionControl";

	import ArrowSquareOut from "phosphor-svelte/lib/ArrowSquareOut";

	import { act } from "$lib/fork/feedStore";
	import { doing, duration, humanText, repeatsTitle, timerLabel } from "$lib/fork/missionControl";

	export let session: FeedSession;
	export let pending: FeedPending | undefined;
	/** The deck can answer prompts too (shown as a hint). */
	export let deckAnswers = false;
	/** One line, for folded "Earlier" sessions. */
	export let compact = false;

	let sending: string | null = null;

	// fork design system (theme.css): LED dot + card variant per state.
	const STATE: Record<string, { dot: string; card: string }> = {
		waiting: { dot: "ad-dot--warn ad-dot--live", card: "ad-card--need" },
		working: { dot: "ad-dot--info ad-dot--live", card: "ad-card--work" },
		done: { dot: "ad-dot--ok", card: "ad-card--done" },
		idle: { dot: "", card: "" },
	};

	const RISK: Record<string, string> = {
		read: "text-sky-300 bg-sky-500/12",
		edit: "text-violet-300 bg-violet-500/14",
		shell: "text-amber-300 bg-amber-500/12",
		destructive: "text-red-300 bg-red-500/16",
		tool: "text-neutral-300 bg-white/6",
	};

	$: look = STATE[session.state] ?? STATE.idle;
	$: prompt = humanText(session.prompt);
	$: reply = humanText(session.reply);
	$: meta = session.name == session.project ? "" : session.project;

	async function decide(action: "allow" | "always" | "deny") {
		if (!pending) return;
		sending = action;
		await act({ action, id: pending.id });
		sending = null;
	}

	const open = () => act({ action: "open", session: session.id });
</script>

{#if compact}
	<li class="flex items-center gap-2.5 py-1.5 text-[13px]">
		<span class="ad-dot {look.dot}"></span>
		<button class="min-w-0 truncate text-left font-medium text-neutral-100 hover:text-white" title={reply || prompt || session.name} on:click={open}
			>{session.name}</button
		>
		<span class="min-w-0 grow truncate text-neutral-500">{reply || prompt}</span>
		<span class="ad-mono shrink-0 text-[11px] tabular-nums text-neutral-500">{timerLabel(session)}</span>
	</li>
{:else}
	<article class="ad-card flex flex-col gap-2.5 p-4 {look.card}">
		<header class="flex items-start gap-3">
			<span class="ad-dot mt-[7px] {look.dot}"></span>
			<div class="min-w-0 grow">
				<h3 class="truncate text-[15px] font-semibold tracking-[-0.01em] text-neutral-50" title={session.name}>{session.name}</h3>
				{#if meta}<p class="ad-mono truncate text-[11px] text-neutral-500" title={session.cwd}>{meta}</p>{/if}
			</div>
			<span class="ad-mono shrink-0 pt-0.5 text-[11px] tabular-nums text-neutral-400">{timerLabel(session)}</span>
		</header>

		{#if pending}
			<div class="ad-inset flex flex-col gap-2.5 p-3">
				<div class="flex items-center gap-2 text-xs">
					<span class="ad-risk {RISK[pending.risk] ?? RISK.tool}">{pending.risk}</span>
					<span class="text-neutral-300">Wants to use {pending.tool}</span>
					<span class="ad-mono ml-auto text-[11px] tabular-nums text-neutral-500" title="Then Claude asks in the app as usual"
						>back to Claude in {duration(pending.left_ms)}</span
					>
				</div>
				<code class="block wrap-anywhere font-mono text-[13px] leading-relaxed text-neutral-50">{pending.detail}</code>
				<div class="flex gap-2 pt-0.5">
					<button class="ad-btn ad-btn--ok" disabled={!!sending} on:click={() => decide("allow")}>Allow</button>
					{#if pending.has_suggestions}
						<button class="ad-btn" disabled={!!sending} on:click={() => decide("always")} title="Allow and don't ask again for this">Always</button>
					{/if}
					<button class="ad-btn ad-btn--danger" disabled={!!sending} on:click={() => decide("deny")}>Deny</button>
				</div>
			</div>
		{:else if session.state == "waiting"}
			<p class="text-sm font-medium text-amber-200">
				{session.activity ? `Needs you: ${session.activity}` : "Waiting for your answer"}
				<span class="font-normal text-neutral-500">· answer in Claude{deckAnswers ? " or on the deck" : ""}</span>
			</p>
		{:else if session.state == "working"}
			<p class="truncate text-[13px] font-medium text-sky-300" title={session.activity ?? ""}>{doing(session.activity).replace(/(\.{2,}|…)+$/, "")}…</p>
			<!-- plugin text can arrive already cut with "..." -->
		{/if}

		{#if session.state == "done" || session.state == "idle"}
			{#if reply}
				<p class="line-clamp-3 text-[13.5px] leading-relaxed text-neutral-200" title={reply}>{reply}</p>
			{:else}
				<p class="text-sm text-neutral-400">Finished. Open it to see the reply.</p>
			{/if}
		{/if}

		{#if prompt && !repeatsTitle(prompt, session.name)}
			<p class="truncate text-xs text-neutral-500" title={prompt}><span class="text-neutral-400">You asked:</span> {prompt}</p>
		{/if}

		<footer class="flex gap-2 pt-1">
			<button class="ad-btn ad-btn--sm" on:click={open}>
				{session.state == "done" ? "Review" : "Open"}
				<ArrowSquareOut size="14" />
			</button>
			{#if session.state == "done"}
				<button class="ad-btn ad-btn--sm ad-btn--ghost" on:click={() => act({ action: "seen", session: session.id })}>Seen</button>
			{/if}
		</footer>
	</article>
{/if}
