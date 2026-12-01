// fork: deck notification settings (Claude plugin notify.rs), edited in Mission Control's Notifications panel.
// Import-free so it runs under `deno test`. Field names mirror the plugin's `notify::Settings`.

export type Sound = "chime" | "tick" | "bell" | "system" | "custom" | "off";
export type Style = "flash" | "strip" | "badge";
export type Mode = "on" | "needs_you" | "muted";

export interface Rule {
	show: boolean;
	sound: boolean;
}

export type EventId = "session_waiting" | "session_done" | "project_needs_you" | "project_done" | "project_other" | "deck_message";

export interface NotifySettings {
	mode: Mode;
	sound: Sound;
	custom_path: string;
	volume: number;
	events: Record<EventId, Rule>;
	muted_projects: string[];
	style: Style;
	duration_secs: number;
	quiet_when_focused: boolean;
}

export const SOUNDS: [Sound, string][] = [
	["tick", "Soft tick"],
	["chime", "Chime"],
	["bell", "Low bell"],
	["system", "Windows notify"],
	["custom", "My own .wav"],
	["off", "No sound"],
];

export const STYLES: [Style, string, string][] = [
	["flash", "Flash the key", "The session's or project's key pulses amber, then settles."],
	["strip", "Message strip", "Text across the home row, with Dismiss / Open / Next."],
	["badge", "Badge only", "A small dot on the key until you look. No motion."],
];

export const MODES: [Mode, string][] = [
	["on", "On"],
	["needs_you", "Needs you only"],
	["muted", "Muted"],
];

export const EVENTS: [EventId, string, string][] = [
	["session_waiting", "Session needs you", "Permission prompt, question, or waiting on you"],
	["session_done", "Session finished", "A Claude Code turn ended"],
	["project_needs_you", "Project reply needs you", "A Claude project asks something"],
	["project_done", "Project reply: done", "A project reports finished work"],
	["project_other", "Other project replies", "Any other project update"],
	["deck_message", "Claude's deck messages", "When Claude puts a message on the deck (always the strip)"],
];

/** Seconds; 0 = until you look. */
export const DURATIONS: [number, string][] = [
	[10, "10 s"],
	[30, "30 s"],
	[60, "1 min"],
	[300, "5 min"],
	[0, "Until I look"],
];

const rule = (show: boolean, sound: boolean): Rule => ({ show, sound });

/** Same defaults as the plugin (Guy's picks: only what needs you, flash, soft tick at 40%). */
export function defaults(): NotifySettings {
	return {
		mode: "on",
		sound: "tick",
		custom_path: "",
		volume: 40,
		events: {
			session_waiting: rule(true, true),
			session_done: rule(false, false),
			project_needs_you: rule(true, true),
			project_done: rule(false, false),
			project_other: rule(false, false),
			deck_message: rule(false, false),
		},
		muted_projects: [],
		style: "flash",
		duration_secs: 30,
		quiet_when_focused: true,
	};
}

const pick = <T extends string>(v: unknown, allowed: readonly [T, ...unknown[]][], fallback: T): T =>
	allowed.some(([id]) => id === v) ? (v as T) : fallback;

/** Fill gaps from an older or partial plugin answer. */
export function normalize(raw: any): NotifySettings {
	const d = defaults();
	const events = { ...d.events };
	for (const [id] of EVENTS) {
		const r = raw?.events?.[id];
		if (r) events[id] = rule(r.show ?? events[id].show, r.sound ?? events[id].sound);
	}
	const volume = Number(raw?.volume);
	const duration = Number(raw?.duration_secs);
	return {
		mode: pick(raw?.mode, MODES, d.mode),
		sound: pick(raw?.sound, SOUNDS, d.sound),
		custom_path: String(raw?.custom_path ?? ""),
		volume: Number.isFinite(volume) ? Math.max(0, Math.min(100, Math.round(volume))) : d.volume,
		events,
		muted_projects: Array.isArray(raw?.muted_projects) ? raw.muted_projects.map(String) : [],
		style: pick(raw?.style, STYLES, d.style),
		duration_secs: Number.isFinite(duration) && duration >= 0 ? Math.round(duration) : d.duration_secs,
		quiet_when_focused: raw?.quiet_when_focused ?? d.quiet_when_focused,
	};
}

export function projectMuted(s: NotifySettings, project: string): boolean {
	return s.muted_projects.some((p) => p.toLowerCase() == project.trim().toLowerCase());
}

/** Mute or unmute one project; returns new settings. */
export function toggleProject(s: NotifySettings, project: string): NotifySettings {
	const name = project.trim();
	if (!name) return s;
	const muted = projectMuted(s, name)
		? s.muted_projects.filter((p) => p.toLowerCase() != name.toLowerCase())
		: [...s.muted_projects, name];
	return { ...s, muted_projects: muted };
}

/** One line for the panel header: what will happen right now. */
export function summary(s: NotifySettings): string {
	if (s.mode == "muted") return "Muted: nothing notifies.";
	const on = EVENTS.filter(([id]) => (s.mode == "on" || id == "session_waiting" || id == "project_needs_you") && (s.events[id].show || s.events[id].sound));
	if (on.length == 0) return "Nothing is set to notify.";
	const sound = s.sound == "off" || s.volume == 0 ? "silent" : `${SOUNDS.find(([id]) => id == s.sound)?.[1] ?? s.sound} at ${s.volume}%`;
	const style = STYLES.find(([id]) => id == s.style)?.[1].toLowerCase() ?? s.style;
	return `${on.length} event${on.length == 1 ? "" : "s"} · ${style} · ${sound}`;
}
