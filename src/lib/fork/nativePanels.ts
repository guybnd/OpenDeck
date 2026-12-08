// fork: which actions get a native settings panel in the editor instead of their plugin's HTML inspector.
// Import-free so it runs under `deno test`.

export type PanelKind = "launch" | "sendtext" | "session" | "ptt" | "info";

const CLAUDE = "com.guybnd.aideck.claude.";
const WHISPER = "com.guybnd.aideck.whisper.";

const KINDS: Record<string, PanelKind> = {
	[CLAUDE + "launch"]: "launch",
	[CLAUDE + "sendtext"]: "sendtext",
	[CLAUDE + "session"]: "session",
	[WHISPER + "ptt"]: "ptt",
};

/** The native panel for an action, or null to keep the plugin's own inspector. */
export function panelFor(uuid: string): PanelKind | null {
	if (KINDS[uuid]) return KINDS[uuid];
	if (uuid.startsWith(CLAUDE) || uuid.startsWith(WHISPER)) return "info";
	return null;
}

export interface LaunchSettings {
	folder: string;
	prompt: string;
	send: boolean;
}

export function launchSettings(s: any): LaunchSettings {
	return { folder: String(s?.folder ?? ""), prompt: String(s?.prompt ?? ""), send: !!s?.send };
}

export interface SendTextSettings {
	text: string;
	enter: boolean;
}

export function sendTextSettings(s: any): SendTextSettings {
	return { text: String(s?.text ?? ""), enter: s?.enter ?? true };
}

export interface PttSettings {
	model: string;
	enter: boolean;
	words: string;
	picked: boolean;
	mic: string;
	target: "auto" | "focused";
	keep_mic: boolean;
	/** Free the model's GPU memory after this many idle minutes; 0 = never. */
	idle_unload: number;
}

/** Choices for push-to-talk's "Free GPU memory after idle" (minutes, 0 = never). */
export const IDLE_MINUTES = [0, 2, 5, 10, 30, 60];

export function pttSettings(s: any): PttSettings {
	return {
		model: String(s?.model ?? ""),
		enter: !!s?.enter,
		words: String(s?.words ?? ""),
		picked: !!s?.picked,
		mic: String(s?.mic ?? ""),
		target: s?.target === "focused" ? "focused" : "auto",
		keep_mic: s?.keep_mic !== false,
		idle_unload: IDLE_MINUTES.includes(Number(s?.idle_unload)) ? Number(s.idle_unload) : 10,
	};
}

export interface PttModel {
	id: string;
	label: string;
	mb: number;
	present: boolean;
	download?: { running: boolean; done: number; total: number; error?: string } | null;
}

/** Status line for the push-to-talk model, as the HTML inspector words it. */
export function modelStatus(m: PttModel | undefined): { tone: "ok" | "warn" | "err" | "info"; text: string } {
	if (!m) return { tone: "info", text: "Connecting…" };
	const d = m.download;
	if (m.present) return { tone: "ok", text: "Model ready. Hold the key, talk, release." };
	if (d?.running) {
		const pct = d.total ? `${Math.floor((100 * d.done) / d.total)}%` : `${Math.floor(d.done / 1048576)} MB`;
		return { tone: "info", text: `Downloading… ${pct}` };
	}
	if (d?.error) return { tone: "err", text: d.error };
	return { tone: "warn", text: `Model not downloaded yet (${m.mb} MB, one time).` };
}
