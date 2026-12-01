<!-- fork: "Recipes" at the top of the action library (redesign B). Drag one onto a key to fill that row,
     or onto a knob for the knob set. DeviceView applies it ($lib/fork/applyRecipe). -->
<script lang="ts">
	import type { Recipe } from "$lib/fork/recipes";

	import ChatCircleText from "phosphor-svelte/lib/ChatCircleText";
	import Faders from "phosphor-svelte/lib/Faders";
	import Lightning from "phosphor-svelte/lib/Lightning";
	import Microphone from "phosphor-svelte/lib/Microphone";
	import Rows from "phosphor-svelte/lib/Rows";
	import ShieldCheck from "phosphor-svelte/lib/ShieldCheck";
	import SlidersHorizontal from "phosphor-svelte/lib/SlidersHorizontal";
	import SquaresFour from "phosphor-svelte/lib/SquaresFour";

	// One icon per recipe so the tiles tell them apart at a glance.
	const ICONS: Record<string, typeof Rows> = {
		approval: ShieldCheck,
		"home-tiles": SquaresFour,
		"home-actions": Lightning,
		talk: Microphone,
		answers: ChatCircleText,
		controls: SlidersHorizontal,
		knobs: Faders,
	};

	import { installedActions } from "$lib/fork/applyRecipe";
	import { available, RECIPES } from "$lib/fork/recipes";

	export let query = "";

	let recipes: Recipe[] = [];
	export async function reload() {
		recipes = available(RECIPES, await installedActions());
	}
	reload();

	$: shown = recipes.filter((r) => (r.name + " " + r.description).toLowerCase().includes(query.toLowerCase().trim()));
</script>

{#if shown.length}
	<details open>
		<summary class="ad-label px-4 py-3 text-neutral-400! hover:text-neutral-200! transition-colors cursor-pointer">
			<span class="ml-1">Recipes</span>
		</summary>
		<div role="list" aria-label="Recipes">
			{#each shown as recipe (recipe.id)}
				<div
					class="flex flex-row items-center mx-2 my-0.5 p-1.5 pl-2 rounded-lg hover:bg-white/5 transition-colors cursor-grab active:cursor-grabbing"
					draggable="true"
					role="listitem"
					title="Drag onto a {recipe.controller == 'Encoder' ? 'knob' : 'key'}: fills {recipe.controller == 'Encoder' ? 'the knobs' : 'its row'}"
					on:dragstart={(event) => {
						if (!event.dataTransfer) return;
						event.dataTransfer.effectAllowed = "copy";
						event.dataTransfer.setData("recipe", recipe.id);
					}}
				>
					<div
						class="mr-3 w-10 h-10 shrink-0 grid place-items-center rounded-[10px] bg-black border border-white/8 shadow-[0_2px_0_#050608] text-violet-400 pointer-events-none"
					>
						<svelte:component this={ICONS[recipe.id] ?? (recipe.controller == "Encoder" ? Faders : Rows)} size={20} />
					</div>
					<div class="min-w-0">
						<div class="text-[13px] font-medium text-neutral-200">{recipe.name}</div>
						<div class="text-xs text-neutral-500">{recipe.description}</div>
					</div>
				</div>
			{/each}
		</div>
	</details>
{/if}
