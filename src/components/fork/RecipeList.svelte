<!-- fork: "Recipes" at the top of the action library (redesign B). Drag one onto a key to fill that row,
     or onto a knob for the knob set. DeviceView applies it ($lib/fork/applyRecipe). -->
<script lang="ts">
	import type { Recipe } from "$lib/fork/recipes";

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
		<summary class="pl-4 py-3 text-lg font-semibold text-neutral-300 hover:bg-neutral-800 transition-colors cursor-pointer">
			<span class="ml-1">Recipes</span>
		</summary>
		<div role="list" aria-label="Recipes">
			{#each shown as recipe (recipe.id)}
				<div
					class="p-2 pl-6 bg-neutral-950 hover:bg-neutral-900 transition-colors border-t border-neutral-800 cursor-grab active:cursor-grabbing"
					draggable="true"
					role="listitem"
					title="Drag onto a {recipe.controller == 'Encoder' ? 'knob' : 'key'}: fills {recipe.controller == 'Encoder' ? 'the knobs' : 'its row'}"
					on:dragstart={(event) => {
						if (!event.dataTransfer) return;
						event.dataTransfer.effectAllowed = "copy";
						event.dataTransfer.setData("recipe", recipe.id);
					}}
				>
					<div class="text-sm text-neutral-200">{recipe.name}</div>
					<div class="text-xs text-neutral-500">{recipe.description}</div>
				</div>
			{/each}
		</div>
	</details>
{/if}
