// fork: which main tab is showing. Mission Control ("sessions") is home; the upstream editor is "deck".
import { writable } from "svelte/store";

export type MainTab = "sessions" | "deck";

const KEY = "aidock.mainTab";

function initial(): MainTab {
	try {
		return localStorage.getItem(KEY) == "deck" ? "deck" : "sessions";
	} catch {
		return "sessions";
	}
}

export const mainTab = writable<MainTab>(initial());

mainTab.subscribe((tab) => {
	try {
		localStorage.setItem(KEY, tab);
	} catch {
		// Storage blocked: start on Mission Control next time.
	}
});
