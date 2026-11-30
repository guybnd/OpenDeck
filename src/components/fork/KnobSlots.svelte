<!-- fork: three-slot knob panel. Click a knob: turn left / press / turn right slots appear under the deck.
     Drop an action on a slot to bind it; click a slot to edit its settings below; trash to clear it. -->
<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Trash from "phosphor-svelte/lib/Trash";

	import { isKnob, isParent, KNOB_SLOTS, type KnobSlot, slotChild } from "$lib/fork/knob";
	import { inspectedKnob } from "$lib/fork/knobStore";
	import { getWebserverUrl } from "$lib/ports";
	import { inspectedInstance } from "$lib/propertyInspector";

	import { invoke } from "@tauri-apps/api/core";

	export let profile: Profile;
	export let device: DeviceInfo;

	$: knob = $inspectedKnob && $inspectedKnob.device == device?.id && $inspectedKnob.profile == profile?.id ? $inspectedKnob : null;
	$: instance = knob ? (profile.sliders[knob.position] ?? null) : null;
	$: wholeKnob = instance && !isKnob(instance) ? instance : null;

	let error = "";
	let dragOver: KnobSlot | null = null;

	const iconUrl = (icon: string) => (icon.startsWith("opendeck/") ? icon.replace("opendeck", "") : getWebserverUrl(icon));

	function knobName(position: number): string {
		// N3: 0 = left small, 1 = big, 2 = right small (see deviceLayouts.ts). Other decks: number them.
		if (device?.id.startsWith("n3-") && device.encoders == 3) return ["Left knob", "Big knob", "Right knob"][position];
		return `Knob ${position + 1}`;
	}

	function handleDragOver(event: DragEvent, slot: KnobSlot) {
		if (!event.dataTransfer?.types.includes("action")) return;
		event.preventDefault();
		event.dataTransfer.dropEffect = "copy";
		dragOver = slot;
	}

	async function setSlot(slot: KnobSlot, action: Action) {
		error = "";
		if (!knob) return;
		if (isParent(action.uuid)) {
			error = `${action.name} can't go in a knob slot.`;
			return;
		}
		try {
			const response: ActionInstance | null = await invoke("set_knob_slot", { context: knob, slot, action });
			if (!response) {
				error = "Couldn't set that slot.";
				return;
			}
			profile.sliders[knob.position] = response;
			profile = profile;
			const child = slotChild(response, slot);
			if (child) $inspectedInstance = child.context;
		} catch (e) {
			error = String(e);
		}
	}

	async function handleDrop(event: DragEvent, slot: KnobSlot) {
		dragOver = null;
		const data = event.dataTransfer?.getData("action");
		if (!data) return;
		event.preventDefault();
		await setSlot(slot, JSON.parse(data));
	}

	async function clearSlot(child: ActionInstance) {
		if (!knob || !instance) return;
		await invoke("remove_instance", { context: child.context });
		const index = instance.children!.indexOf(child);
		instance.children!.splice(index, 1);
		instance.settings.slots?.splice(index, 1);
		profile.sliders[knob.position] = instance;
		profile = profile;
		if ($inspectedInstance == child.context) $inspectedInstance = null;
	}

	async function useSlots() {
		if (!knob || !wholeKnob) return;
		await invoke("remove_instance", { context: wholeKnob.context });
		profile.sliders[knob.position] = null;
		profile = profile;
		$inspectedInstance = null;
	}
</script>

{#if knob}
	<div class="px-4 py-3 bg-neutral-800 border-t border-neutral-700 text-neutral-300" role="region" aria-label="{knobName(knob.position)} slots">
		<div class="flex flex-row items-baseline gap-3 mb-2">
			<h2 class="font-semibold">{knobName(knob.position)}</h2>
			{#if !wholeKnob}
				<span class="text-xs text-neutral-400">Drop an action on a slot. Click a slot to edit it.</span>
			{/if}
			<button class="ml-auto text-neutral-400 hover:text-neutral-200" on:click={() => ($inspectedKnob = null)} aria-label="Close knob slots">✕</button>
		</div>

		{#if wholeKnob}
			<div class="flex flex-row items-center gap-3 text-sm">
				<span>This knob runs <b>{wholeKnob.action.name}</b> for turning and pressing.</span>
				<button class="px-3 py-1 rounded-md border border-neutral-600 hover:bg-neutral-700" on:click={useSlots}>Use separate actions instead</button>
			</div>
		{:else}
			<div class="grid grid-cols-3 gap-3">
				{#each KNOB_SLOTS as slot (slot.id)}
					{@const child = slotChild(instance, slot.id)}
					<!-- svelte-ignore a11y-no-noninteractive-element-interactions a11y-click-events-have-key-events -->
					<div
						class="flex flex-row items-center gap-2 min-w-0 p-2 rounded-lg border-2 transition-colors cursor-pointer"
						class:border-dashed={!child}
						class:border-neutral-600={dragOver != slot.id && !(child && $inspectedInstance == child.context)}
						class:border-blue-500={dragOver == slot.id || (child && $inspectedInstance == child.context)}
						class:bg-neutral-700={dragOver == slot.id}
						on:dragover={(e) => handleDragOver(e, slot.id)}
						on:dragleave={() => (dragOver = null)}
						on:drop={(e) => handleDrop(e, slot.id)}
						on:click={() => ($inspectedInstance = child ? child.context : $inspectedInstance)}
						role="group"
						aria-label="{slot.label} slot{child ? ': ' + child.action.name : ', empty'}"
					>
						<span class="text-2xl w-7 text-center shrink-0" aria-hidden="true">{slot.glyph}</span>
						{#if child}
							<img src={iconUrl(child.action.icon)} class="shrink-0 w-10 h-10 rounded-md bg-black" alt="" />
						{/if}
						<div class="flex flex-col min-w-0">
							<span class="text-xs uppercase tracking-wide text-neutral-400">{slot.label}</span>
							<span class="text-sm truncate" class:text-neutral-500={!child}>{child ? child.action.name : "Drop an action here"}</span>
						</div>
						{#if child}
							<button class="ml-auto shrink-0" on:click|stopPropagation={() => clearSlot(child)} aria-label="Clear {slot.label} slot">
								<Trash size="20" class="text-neutral-400 hover:text-red-400" />
							</button>
						{/if}
					</div>
				{/each}
			</div>
			<p class="mt-2 text-xs text-neutral-500">Turning runs the action once per click. Knob actions like Speaker Volume go on the knob itself.</p>
		{/if}
		{#if error}<p class="mt-1 text-xs text-red-400">{error}</p>{/if}
	</div>
{/if}
