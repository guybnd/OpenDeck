// fork: ready-made "recipes" for the editor library (redesign B): drop one on a key and it fills that row
// (or, for knob recipes, the knobs). Import-free so it runs under `deno test`.

export interface RecipeSlot {
	uuid: string;
	settings?: Record<string, unknown>;
}

export interface Recipe {
	id: string;
	name: string;
	description: string;
	controller: "Keypad" | "Encoder";
	slots: RecipeSlot[];
}

const C = "com.guybnd.aideck.claude.";
const W = "com.guybnd.aideck.whisper.";

export const RECIPES: Recipe[] = [
	{
		id: "approval",
		name: "Approval row",
		description: "Allow · Always · Deny for Claude's permission prompts",
		controller: "Keypad",
		slots: [{ uuid: C + "allow" }, { uuid: C + "always" }, { uuid: C + "deny" }],
	},
	{
		id: "home-tiles",
		name: "Session tiles",
		description: "The three most urgent sessions, selected one framed",
		controller: "Keypad",
		slots: [{ uuid: C + "homeslot" }, { uuid: C + "homeslot" }, { uuid: C + "homeslot" }],
	},
	{
		id: "home-actions",
		name: "Next-step row",
		description: "What to do next for the selected session",
		controller: "Keypad",
		slots: [{ uuid: C + "homeaction1" }, { uuid: C + "homeaction2" }, { uuid: C + "homeaction3" }],
	},
	{
		id: "talk",
		name: "Talk cluster",
		description: "Talk here · Talk to session · Send / Redo (push-to-talk plugin)",
		controller: "Keypad",
		slots: [{ uuid: W + "ptt", settings: { target: "focused" } }, { uuid: W + "ptt", settings: { target: "auto" } }, { uuid: W + "send" }],
	},
	{
		id: "answers",
		name: "Answer row",
		description: "Answer 1-3 for questions Claude asks the deck",
		controller: "Keypad",
		slots: [{ uuid: C + "answer1" }, { uuid: C + "answer2" }, { uuid: C + "answer3" }],
	},
	{
		id: "controls",
		name: "Session controls",
		description: "Permission mode · Model · Effort",
		controller: "Keypad",
		slots: [{ uuid: C + "mode" }, { uuid: C + "model" }, { uuid: C + "effort" }],
	},
	{
		id: "knobs",
		name: "Knob set",
		description: "Projects / Back · Browse sessions · Speaker volume",
		controller: "Encoder",
		slots: [{ uuid: C + "steer" }, { uuid: C + "scroll" }, { uuid: C + "volume" }],
	},
];

export interface Placement {
	controller: "Keypad" | "Encoder";
	position: number;
	slot: RecipeSlot;
}

/**
 * Where a recipe's actions go when dropped on (controller, position) of a device with `columns` keys per row
 * and `keys` / `encoders` slots. Keypad recipes fill the drop key's row from its first column; knob recipes
 * fill the knobs from the first. Slots past the end of the row or device are left out.
 */
export function placements(recipe: Recipe, position: number, columns: number, keys: number, encoders: number): Placement[] {
	if (recipe.controller == "Encoder") {
		return recipe.slots.slice(0, encoders).map((slot, i) => ({ controller: "Encoder", position: i, slot }));
	}
	const start = Math.floor(position / columns) * columns;
	return recipe.slots
		.slice(0, columns)
		.map((slot, i) => ({ controller: "Keypad" as const, position: start + i, slot }))
		.filter((p) => p.position < keys);
}

/** Recipes whose actions are all installed (the push-to-talk plugin is optional). */
export function available(recipes: Recipe[], installed: Set<string>): Recipe[] {
	return recipes.filter((r) => r.slots.every((s) => installed.has(s.uuid)));
}
