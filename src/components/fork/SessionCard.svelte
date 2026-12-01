<!-- fork: one live Claude Code session on the Mission Control board. Answers "what happened, do I need to act":
     needs you = the question or Allow/Deny; working = what it's doing; done = the start of Claude's last reply. -->
<script lang="ts">
	import type { FeedPending, FeedSession } from "$lib/fork/missionControl";

	import ArrowSquareOut from "phosphor-svelte/lib/ArrowSquareOut";

	import { act } from "$lib/fork/feedStore";
	import { doing, duration, humanText, timerLabel } from "$lib/fork/missionControl";

	export let session: FeedSession;
	export let pending: FeedPending | undefined;
	/** The deck can answer prompts too (shown as a hint). */
	export let deckAnswers = false;
	/** One line, for folded "Earlier" sessions. */
	export let compact = false;

	let sending: string | null = null;

	const STATE: Record<string, { dot: string; ring: string }> = {
		waiting: { dot: "bg-amber-400", ring: "border-amber-500/70" },
		working: { dot: "bg-sky-400", ring: "border-neutral-700" },
		done: { dot: "bg-emerald-400", ring: "border-emerald-600/40" },
		idle: { dot: "bg-neutral-500", ring: "border-neutral-700" },
	};

	const RISK: Record<string, string> = {
		read: "text-sky-300 bg-sky-500/10",
		edit: "text-violet-300 bg-violet-500/10",
		shell: "text-amber-300 bg-amber-500/10",
		destructive: "text-red-300 bg-red-500/15",
		tool: "text-neutral-300 bg-neutral-500/15",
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
	<li class="flex items-center gap-2 py-1 text-sm">
		<span class="h-2 w-2 shrink-0 rounded-full {look.dot}"></span>
		<button class="min-w-0 truncate text-left text-neutral-200 hover:underline" title={reply || prompt || session.name} on:click={open}>{session.name}</button>
		<span class="min-w-0 grow truncate text-neutral-500">{reply || prompt}</span>
		<span class="shrink-0 text-xs tabular-nums text-neutral-500">{timerLabel(session)}</span>
	</li>
{:else}
	<article class="flex flex-col gap-2 rounded-xl border bg-neutral-800/70 p-4 {look.ring}" class:pulse={session.state == "waiting"}>
		<header class="flex items-start gap-3">
			<span class="mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full {look.dot}" class:animate-pulse={session.state == "working"}></span>
			<div class="min-w-0 grow">
				<h3 class="truncate text-[15px] font-semibold text-neutral-100" title={session.name}>{session.name}</h3>
				{#if meta}<p class="truncate text-xs text-neutral-500" title={session.cwd}>{meta}</p>{/if}
			</div>
			<span class="shrink-0 text-xs tabular-nums text-neutral-400">{timerLabel(session)}</span>
		</header>

		{#if pending}
			<div class="flex flex-col gap-2 rounded-lg bg-neutral-900/80 p-3">
				<div class="flex items-center gap-2 text-xs">
					<span class="rounded px-1.5 py-0.5 font-semibold uppercase tracking-wide {RISK[pending.risk] ?? RISK.tool}">{pending.risk}</span>
					<span class="text-neutral-300">Wants to use {pending.tool}</span>
					<span class="ml-auto tabular-nums text-neutral-500" title="Then Claude asks in the app as usual">back to Claude in {duration(pending.left_ms)}</span>
				</div>
				<code class="block break-all font-mono text-sm text-neutral-100">{pending.detail}</code>
				<div class="flex gap-2">
					<button class="btn bg-emerald-600 text-white hover:bg-emerald-500" disabled={!!sending} on:click={() => decide("allow")}>Allow</button>
					{#if pending.has_suggestions}
						<button class="btn bg-neutral-700 text-neutral-100 hover:bg-neutral-600" disabled={!!sending} on:click={() => decide("always")} title="Allow and don't ask again for this"
							>Always</button
						>
					{/if}
					<button class="btn bg-neutral-700 text-neutral-100 hover:bg-red-600" disabled={!!sending} on:click={() => decide("deny")}>Deny</button>
				</div>
			</div>
		{:else if session.state == "waiting"}
			<p class="text-sm font-medium text-amber-200">
				{session.activity ? `Needs you: ${session.activity}` : "Waiting for your answer"}
				<span class="font-normal text-neutral-500">· answer in Claude{deckAnswers ? " or on the deck" : ""}</span>
			</p>
		{:else if session.state == "working"}
			<p class="truncate text-sm text-sky-200" title={session.activity ?? ""}>{doing(session.activity)}…</p>
		{/if}

		{#if session.state == "done" || session.state == "idle"}
			{#if reply}
				<p class="line-clamp-3 text-sm text-neutral-200" title={reply}>{reply}</p>
			{:else}
				<p class="text-sm text-neutral-400">Finished. Open it to see the reply.</p>
			{/if}
		{/if}

		{#if prompt && prompt != session.name}
			<p class="truncate text-xs text-neutral-500" title={prompt}>You asked: {prompt}</p>
		{/if}

		<footer class="flex gap-2 pt-1">
			<button class="btn bg-neutral-700 text-neutral-100 hover:bg-neutral-600" on:click={open}>
				{session.state == "done" ? "Review" : "Open"}
				<ArrowSquareOut size="14" />
			</button>
			{#if session.state == "done"}
				<button class="btn text-neutral-300 hover:bg-neutral-700" on:click={() => act({ action: "seen", session: session.id })}>Seen</button>
			{/if}
		</footer>
	</article>
{/if}

<style>
	.btn {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.3rem 0.75rem;
		font-size: 0.875rem;
		border-radius: 0.5rem;
		transition: background-color 0.15s;
	}
	.btn:disabled {
		opacity: 0.6;
		cursor: wait;
	}
	.pulse {
		animation: needs 1.2s ease-in-out infinite alternate;
	}
	@keyframes needs {
		from {
			box-shadow: 0 0 0 0 rgb(245 158 11 / 0);
		}
		to {
			box-shadow: 0 0 0 3px rgb(245 158 11 / 0.25);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.pulse {
			animation: none;
		}
	}
</style>
