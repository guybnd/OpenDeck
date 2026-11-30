// fork: which knob's slot panel is open (see components/fork/KnobSlots.svelte).
import type { Context } from "../Context.ts";

import { type Writable, writable } from "svelte/store";

export const inspectedKnob: Writable<Context | null> = writable(null);
