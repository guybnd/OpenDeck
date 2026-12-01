<!-- fork: one live Claude Code session on the Mission Control board. -->
<script lang="ts">
	import type { FeedPending, FeedSession } from "$lib/fork/missionControl";

	import ArrowSquareOut from "phosphor-svelte/lib/ArrowSquareOut";

	import { act } from "$lib/fork/feedStore";
	import { duration, humanText, timerLabel, tokens } from "$lib/fork/missionControl";

	export let session: FeedSession;
	export let pending: FeedPending | undefined;
	/** The deck can answer prompts too (shown as a hint). */
	export let deckAnswers = false;

	let sending: string | null = null;

	const STATE: Record<string, { label: string; dot: string; ring: string }> = {
		waiting: { label: "needs you", dot: "bg-amber-400", ring: "border-amber-500/70" },
		working: { label: "working", dot: "bg-sky-400", ring: "border-neutral-700" },
		done: { label: "done", dot: "bg-emerald-400", ring: "border-emerald-600/50" },
		idle: { label: "idle", dot: "bg-neutral-500", ring: "border-neutral-700" },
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
	$: subtitle = [
		session.name == session.project ? "" : session.project,
		look.label,
		session.turn_tools ? `${session.turn_tools} tool ${session.turn_tools == 1 ? "call" : "calls"}` : "",
		session.state == "done" && session.last_turn_tokens ? tokens(session.last_turn_tokens) : "",
	]
		.filter(Boolean)
		.join(" · ");

	async function decide(action: "allow" | "always" | "deny") {
		if (!pending) return;
		sending = action;
		await act({ action, id: pending.id });
		sending = null;
	}
</script>

<article class="rounded-xl border bg-neutral-800/70 p-4 flex flex-col gap-2 {look.ring}" class:pulse={session.state == "waiting"}>
	<header class="flex items-start gap-3">
		<span class="mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full {look.dot}" class:animate-pulse={session.state == "working"}></span>
		<div class="min-w-0 grow">
			<h3 class="truncate text-[15px] font-semibold text-neutral-100" title={session.name}>{session.name}</h3>
			<p class="truncate text-xs text-neutral-400" title={session.cwd}>
				{subtitle}
			</p>
		</div>
		<span class="shrink-0 text-xs tabular-nums text-neutral-400">{timerLabel(session)}</span>
	</header>

	{#if pending}
		<div class="rounded-lg bg-neutral-900/80 p-3 flex flex-col gap-2">
			<div class="flex items-center gap-2 text-xs">
				<span class="rounded px-1.5 py-0.5 font-semibold uppercase tracking-wide {RISK[pending.risk] ?? RISK.tool}">{pending.risk}</span>
				<span class="text-neutral-300">Wants to use {pending.tool}</span>
				<span class="ml-auto tabular-nums text-neutral-500" title="Then Claude asks in the app as usual">back to Claude in {duration(pending.left_ms)}</span>
			</div>
			<code class="block break-all font-mono text-sm text-neutral-100">{pending.detail}</code>
			<div class="flex gap-2">
				<button class="btn bg-emerald-600 hover:bg-emerald-500 text-white" disabled={!!sending} on:click={() => decide("allow")}>Allow</button>
				{#if pending.has_suggestions}
					<button
						class="btn bg-neutral-700 hover:bg-neutral-600 text-neutral-100"
						disabled={!!sending}
						on:click={() => decide("always")}
						title="Allow and don't ask again for this">Always</button
					>
				{/if}
				<button class="btn bg-neutral-700 hover:bg-red-600 text-neutral-100" disabled={!!sending} on:click={() => decide("deny")}>Deny</button>
			</div>
		</div>
	{:else if session.state == "waiting"}
		<p class="text-sm text-amber-200/90">
			{session.activity ? `Waiting on: ${session.activity}` : "Waiting for you"}
			<span class="text-neutral-500">· answer in Claude{deckAnswers ? " or on the deck" : ""}</span>
		</p>
	{:else if session.activity && session.state == "working"}
		<p class="truncate font-mono text-sm text-neutral-300" title={session.activity}>{session.activity}</p>
	{/if}

	{#if prompt && prompt != session.name}
		<p class="line-clamp-2 text-sm italic text-neutral-400" title={prompt}>"{prompt}"</p>
	{/if}

	<footer class="flex gap-2 pt-1">
		<button class="btn bg-neutral-700 hover:bg-neutral-600 text-neutral-100" on:click={() => act({ action: "open", session: session.id })}>
			{session.state == "done" ? "Review" : "Open"}
			<ArrowSquareOut size="14" />
		</button>
		{#if session.state == "done"}
			<button class="btn text-neutral-300 hover:bg-neutral-700" on:click={() => act({ action: "seen", session: session.id })}>Seen</button>
		{/if}
	</footer>
</article>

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
