// fork: layout export/import (src-tauri/src/fork/layout_share.rs). Types mirror the Rust structs.

export type DeviceShape = { name: string; rows: number; columns: number; encoders: number; touchpoints: number; infobars: number };
export type PluginUse = { id: string; name: string; actions: string[] };
export type ProfilePlan = { id: string; exists: boolean; keep_both_id: string };
export type LayoutPreview = {
	path: string;
	exported: string;
	app_version: string;
	source_device: DeviceShape;
	same_controls: boolean;
	selected_profile: string | null;
	profiles: ProfilePlan[];
	missing_plugins: PluginUse[];
	skipped: string[];
};

const plural = (n: number, one: string, many = one + "s") => `${n} ${n == 1 ? one : many}`;

/** "3×3 keys, 3 knobs" */
export function describeShape(shape: DeviceShape): string {
	const parts = [`${shape.columns}×${shape.rows} keys`];
	if (shape.encoders) parts.push(plural(shape.encoders, "knob"));
	if (shape.touchpoints) parts.push(plural(shape.touchpoints, "touch point"));
	return parts.join(", ");
}

/** Plain-language warnings to show before importing. */
export function previewWarnings(preview: LayoutPreview, target: DeviceShape): string[] {
	const warnings: string[] = [];
	if (!preview.same_controls) {
		warnings.push(
			`Made for a different deck (${describeShape(preview.source_device)}; this one has ${describeShape(target)}). ` +
				"Controls this deck doesn't have are left out.",
		);
	}
	for (const plugin of preview.missing_plugins) {
		const what = plugin.actions.length ? ` (${plugin.actions.join(", ")})` : "";
		warnings.push(`Plugin not installed: ${plugin.name}${what}. Those keys come in empty; install the plugin and import again to get them.`);
	}
	if (preview.skipped.length) warnings.push(`${plural(preview.skipped.length, "entry", "entries")} in the file were damaged or unsafe and are skipped.`);
	return warnings;
}

/** Profiles whose name is already on this deck. */
export function clashes(preview: LayoutPreview): ProfilePlan[] {
	return preview.profiles.filter((p) => p.exists);
}

export function displayName(id: string): string {
	return id.includes("/") ? id.replace("/", " / ") : id;
}
