import type { researchCalls } from "./calls";
import type { ResearchPreset, ResearchPresetPut } from "./shapes";

// What the preset editor calls: the shared presets on the research screen, and an owner's in its settings panel.
export interface PresetEditorList {
  default: { name: string; shared: boolean } | null;
  presets: ResearchPreset[];
  // The shared ones beside an owner's, which are read and copied there and nothing else.
  shared: ResearchPreset[];
}

export interface PresetEditorApi {
  list: () => Promise<PresetEditorList>;
  // Makes the preset of the name, or replaces it whole.
  put: (name: string, preset: ResearchPresetPut) => Promise<unknown>;
  remove: (name: string) => Promise<void>;
  // Left out where the list has no default to choose.
  setDefault?: (name: string) => Promise<void>;
}

/** The pack's sentences for an owner's preset refusal codes; the shared presets' calls answer their sentence. */
export const PRESET_PUT_REFUSALS: Record<string, string> = { "bad-request": "research-presets.error.preset_refused", conflict: "research-presets.error.preset_taken" };
export const PRESET_REMOVE_REFUSALS: Record<string, string> = { "not-found": "research-presets.error.no_preset", conflict: "research-presets.error.preset_default_held" };

export const sharedPresets = (calls: ReturnType<typeof researchCalls>): PresetEditorApi => ({
  list: async () => ({ default: null, presets: await calls.presets(), shared: [] }),
  put: (name, preset) => calls.putPreset(name, preset),
  remove: (name) => calls.removePreset(name)
});
