// fork: put a recipe's actions on the deck (editor library, redesign B).
import type { ActionInstance } from "../ActionInstance.ts";
import type { Action } from "../Action.ts";
import type { DeviceInfo } from "../DeviceInfo.ts";
import type { Profile } from "../Profile.ts";
import type { Recipe } from "./recipes.ts";

import { placements } from "./recipes.ts";

import { invoke } from "@tauri-apps/api/core";

async function allActions(): Promise<Map<string, Action>> {
	const categories: { [name: string]: { actions: Action[] } } = await invoke("get_categories");
	return new Map(Object.values(categories).flatMap((c) => c.actions.map((a) => [a.uuid, a] as [string, Action])));
}

/** Installed action ids, to hide recipes whose plugin isn't there. */
export async function installedActions(): Promise<Set<string>> {
	return new Set((await allActions()).keys());
}

/** Fill the drop key's row (or the knobs) with the recipe, replacing what's there. Returns the profile to re-assign. */
export async function applyRecipe(recipe: Recipe, device: DeviceInfo, profile: Profile, position: number): Promise<Profile> {
	const actions = await allActions();
	for (const place of placements(recipe, position, device.columns, profile.keys.length, profile.sliders.length)) {
		const action = actions.get(place.slot.uuid);
		if (!action) continue;
		const array = place.controller == "Encoder" ? profile.sliders : profile.keys;
		const context = { device: device.id, profile: profile.id, controller: place.controller, position: place.position };
		if (array[place.position]) {
			await invoke("remove_instance", { context: array[place.position]!.context });
			array[place.position] = null;
		}
		const instance: ActionInstance | null = await invoke("create_instance", { context, action });
		if (instance && place.slot.settings) {
			instance.settings = { ...(instance.settings ?? {}), ...place.slot.settings };
			await invoke("fork_set_settings", { context: instance.context, settings: instance.settings });
		}
		array[place.position] = instance;
	}
	return profile;
}
