// The file a node preset is shared as. What the unit's own reading fills in may be
// left out; anything of another type, or a field there is none of, refuses the file before anything is sent. Whether
// the map stands is the research unit's to say.

import { presetMapOf } from "./shapes";

import { flag, listOf, optional, orNull, readSharedFile, shape, text } from "./shared-file";

import type { ResearchPreset, ResearchPresetLink, ResearchPresetMap, ResearchPresetNode } from "./shapes";
import type { Check, FileFault } from "./shared-file";

export const PRESET_FILE_FORMAT = "bmo-research-preset";
export const PRESET_FILE_VERSION = 1;

export interface PresetFile {
  format: typeof PRESET_FILE_FORMAT;
  version: typeof PRESET_FILE_VERSION;
  name: string;
  purpose: string;
  map: ResearchPresetMap;
}

export type PresetFileRead = { file: PresetFile; fault: null } | { file: null; fault: FileFault };

export function presetFileName(name: string): string {
  return `${name}.bmo-research-preset.json`;
}

export function presetFileOf({ name, purpose, map }: Pick<ResearchPreset, "name" | "purpose" | "map">): PresetFile {
  return { format: PRESET_FILE_FORMAT, version: PRESET_FILE_VERSION, name, purpose, map };
}

// Where a node was placed; null, as none, is a node never placed.
const place = optional(orNull(Number.isFinite));

const node = shape({ key: text, ko: text, en: text, holds: text, optional: optional(flag), x: place, y: place } satisfies Record<keyof ResearchPresetNode, Check>);
const link = shape({ from: text, to: text, label: optional(orNull(text)) } satisfies Record<keyof ResearchPresetLink, Check>);
const map = shape({ nodes: listOf(node), links: optional(orNull(listOf(link))) } satisfies Record<keyof ResearchPresetMap, Check>);
const whole = shape({ format: text, version: Number.isSafeInteger, name: text, purpose: optional(orNull(text)), map });

export function parsePresetFile(source: string): PresetFileRead {
  const { value, fault } = readSharedFile(source, PRESET_FILE_FORMAT, PRESET_FILE_VERSION);

  if (value === null) return { file: null, fault };
  if (!whole(value)) return { file: null, fault: "shape" };

  const { name, purpose, map } = value as Pick<PresetFile, "name" | "purpose" | "map">;

  return { file: presetFileOf({ name, purpose: purpose ?? "", map: presetMapOf(map) }), fault: null };
}
