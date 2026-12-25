// An owner's presets as the panel and its editor call them, each at the path the daemon's API
// writes it (`docs/api.md`, 「owned presets」). The caller hands the call itself, so this module names no address.

import type { ResearchPreset, ResearchPresetPut } from "./shapes";

export type Call = <T>(path: string, options?: { method?: "PUT" | "PATCH" | "DELETE"; body?: unknown }) => Promise<T>;

export interface OwnedPresets {
  default: { name: string; shared: boolean } | null;
  presets: ResearchPreset[];
  shared: ResearchPreset[];
}

export function ownedPresets(call: Call, owner: string) {
  const root = `/owned-presets/${encodeURIComponent(owner)}`;
  const at = (name: string) => `${root}/${encodeURIComponent(name)}`;

  return {
    list: () => call<OwnedPresets>(root),
    put: (name: string, preset: ResearchPresetPut) => call<unknown>(at(name), { method: "PUT", body: preset }),
    remove: async (name: string) => void (await call<null>(at(name), { method: "DELETE" })),
    setDefault: async (name: string | null) => void (await call<OwnedPresets>(root, { method: "PATCH", body: { default: name } }))
  };
}
