// The research daemon as the screens call it, through the console's relay, each at the path the daemon's API
// writes it (`docs/api.md`). A refusal is thrown with the pack's sentence for its code as `data.message`, which
// `failureText` reads.

import { relayCall } from "bmo-ui/app/domain/relay";

import { useI18n } from "vue-i18n";

import { presetLinkOf, presetMapOf } from "./shapes";

import type { RelayOptions } from "bmo-ui/app/domain/relay";
import type { Translate } from "bmo-ui/shared/wording";
import type {
  ResearchAsk,
  ResearchCalendar,
  ResearchCategoryView,
  ResearchHold,
  ResearchItem,
  ResearchItemChange,
  ResearchLogLine,
  ResearchNewSource,
  ResearchNewTopic,
  ResearchOrigin,
  ResearchPreset,
  ResearchPresetPut,
  ResearchQueuePage,
  ResearchRunDetail,
  ResearchRunMap,
  ResearchRunView,
  ResearchSettingsChange,
  ResearchSettingsView,
  ResearchSource,
  ResearchSourceChange,
  ResearchStateChange,
  ResearchStateView,
  ResearchTopicChange
} from "./shapes";

/** The name the console relays the daemon under, as the manifest's `serviceName` states it. */
export const SERVICE = "research-presets";

const key = (name: string): string => `research-presets.error.${name}`;

type Codes = Readonly<Record<string, string>>;

// The daemon's codes that say nothing a person acts on, each said as a failure on its side.
const FAILED: Codes = {
  "bad-request": "failed",
  unauthorized: "failed",
  "no-route": "failed",
  failed: "failed",
  "upstream-failed": "failed",
  unavailable: "failed",
  forbidden: "forbidden"
};

// What each call's refusals say, by what was asked.
const READ: Codes = { ...FAILED, "not-found": "no_item" };
const STATE: Codes = { ...FAILED, "not-found": "no_category" };
const ASK: Codes = { ...FAILED, "bad-request": "ask_refused", "not-found": "no_category", conflict: "ask_conflict" };
const FOLLOW: Codes = { ...FAILED, "bad-request": "follow_refused", "not-found": "follow_missing", conflict: "follow_conflict" };
const DISMISS: Codes = { ...FAILED, "not-found": "no_item", conflict: "dismiss_conflict" };
const REASK: Codes = { ...FAILED, "not-found": "no_item", conflict: "reask_conflict" };
const FRONT: Codes = { ...FAILED, "not-found": "no_item", conflict: "front_conflict" };
const RUN: Codes = { ...FAILED, "not-found": "no_run" };
const RUN_MAP: Codes = { ...FAILED, "not-found": "no_map" };
const TOPIC_ADD: Codes = { ...FAILED, "bad-request": "topic_refused", conflict: "topic_taken" };
const TOPIC_CHANGE: Codes = { ...FAILED, "bad-request": "topic_refused", "not-found": "no_category", conflict: "topic_held" };
const SOURCE_ADD: Codes = { ...FAILED, "bad-request": "source_refused", "not-found": "no_category" };
const SOURCE_CHANGE: Codes = { ...FAILED, "bad-request": "source_refused", "not-found": "no_source" };
const PRESET_PUT: Codes = { ...FAILED, "bad-request": "preset_refused", conflict: "preset_taken" };
const PRESET_REMOVE: Codes = { ...FAILED, "not-found": "no_preset", conflict: "preset_held" };
const SETTINGS: Codes = { ...FAILED, "bad-request": "refused" };

interface Thrown {
  statusCode?: number;
  data?: { code?: string } | null;
}

interface UnitCategoryState {
  categoryName: string;
  state: string;
  waitingCount: number;
  runningCount: number;
  stuckCount: number;
}

interface UnitState {
  state: string;
  changedAt: number | null;
  categories: UnitCategoryState[];
  holds: ResearchHold[];
}

interface UnitCategory {
  name: string;
  purpose: string;
  shape: string;
  cadenceMinutes: number;
  gatherMinutes: number | null;
  provider: string | null;
  model: string | null;
  instruction?: string | null;
  calendar?: { realm?: string; calendarId?: string } | null;
  preset?: string | null;
  state: string;
  stateAt: number | null;
}

type UnitSettings = Omit<ResearchSettingsView, "roles"> & { branchRoles?: string[] };

// The calendar a category names, where it names one of the two realms and an id.
function calendarOf(value: UnitCategory["calendar"]): ResearchCalendar | null {
  const realm = value?.realm;
  const calendarId = value?.calendarId?.trim() ?? "";

  return (realm === "mine" || realm === "organization") && calendarId !== "" ? { realm, calendarId } : null;
}

// Every category the daemon holds, in its order, with the state and the part of the queue the state names for it.
function stateOf(state: UnitState, categories: readonly UnitCategory[]): ResearchStateView {
  const counted = new Map(state.categories.map((one) => [one.categoryName, one]));

  return {
    state: state.state,
    changedAt: state.changedAt ?? null,
    categories: categories.map((category): ResearchCategoryView => {
      const standing = counted.get(category.name);

      return {
        name: category.name,
        purpose: category.purpose,
        shape: category.shape,
        cadenceMinutes: category.cadenceMinutes,
        gatherMinutes: category.gatherMinutes ?? null,
        provider: category.provider ?? null,
        model: category.model ?? null,
        instruction: category.instruction ?? null,
        calendar: calendarOf(category.calendar),
        preset: category.preset ?? null,
        state: standing?.state ?? category.state,
        stateAt: category.stateAt ?? null,
        waitingCount: standing?.waitingCount ?? 0,
        runningCount: standing?.runningCount ?? 0,
        stuckCount: standing?.stuckCount ?? 0
      };
    }),
    holds: (state.holds ?? []).map((hold) => ({ registration: hold.registration, reason: hold.reason, since: hold.since, reported: hold.reported, categoryNames: hold.categoryNames ?? [] }))
  };
}

// An item with every field the screen reads standing, null where the daemon leaves one out.
function itemOf(item: ResearchItem): ResearchItem {
  const origin: Partial<ResearchOrigin> = item.origin ?? {};

  return {
    ...item,
    maker: item.maker ?? null,
    address: item.address ?? null,
    asked: item.asked === true,
    origin: {
      kind: origin.kind ?? (item.asked === true ? "asked" : "source"),
      source: origin.source ?? null,
      because: origin.because ?? null,
      itemId: origin.itemId ?? null,
      documentId: origin.documentId ?? null,
      title: origin.title ?? null,
      shareUrl: origin.shareUrl ?? null
    },
    retryAt: item.retryAt ?? null,
    runId: item.runId ?? null,
    documentId: item.documentId ?? null,
    title: item.title ?? null,
    shareUrl: item.shareUrl ?? null,
    languages: item.languages ?? [],
    narrations: item.narrations ?? [],
    fit: item.fit === true,
    fitNodes: item.fitNodes ?? [],
    repairItemId: item.repairItemId ?? null,
    error: item.error ?? null,
    errorAt: item.errorAt ?? null
  };
}

function runOf(run: ResearchRunView): ResearchRunView {
  return {
    ...run,
    outcome: run.outcome ?? null,
    closesAt: run.closesAt ?? null,
    finishedAt: run.finishedAt ?? null,
    documentId: run.documentId ?? null,
    link: run.link ?? null,
    error: run.error ?? null,
    branches: run.branches ?? 0
  };
}

function sourceOf(source: ResearchSource): ResearchSource {
  return {
    ...source,
    query: source.query ?? null,
    filter: { require: source.filter?.require ?? [], exclude: source.filter?.exclude ?? [] },
    everyMinutes: source.everyMinutes ?? null,
    failureCount: source.failureCount ?? 0,
    lastError: source.lastError ?? null,
    readAt: source.readAt ?? null
  };
}

const presetOf = (preset: ResearchPreset): ResearchPreset => ({ name: preset.name, purpose: preset.purpose, map: presetMapOf(preset.map), updatedAt: preset.updatedAt });

// The roles a branch may be started as, each named as the role tab names it.
const settingsOf = ({ branchRoles, ...settings }: UnitSettings): ResearchSettingsView => ({
  ...settings,
  hostIntervalMs: settings.hostIntervalMs ?? null,
  engineIntervalMs: settings.engineIntervalMs ?? null,
  keys: (settings.keys ?? []).map((one) => ({ key: one.key, branches: one.branches, minutes: one.minutes })),
  engines: settings.engines ?? null,
  enginesUnread: settings.enginesUnread ?? null,
  roles: (branchRoles ?? []).map((name) => ({ name, label: name }))
});

// How many pages of sources one read walks at most: a deployment registers a few dozen.
const SOURCE_PAGES = 10;

export function researchCalls(t: Translate) {
  async function call<T>(path: string, codes: Codes, method?: "POST" | "PUT" | "PATCH" | "DELETE", body?: unknown, query?: Record<string, string | number>): Promise<T> {
    try {
      return await relayCall<T>(SERVICE, path, { method, body, query } as RelayOptions);
    } catch (error) {
      const { statusCode, data } = error as Thrown;
      const code = data?.code === undefined ? undefined : codes[data.code];
      const said = code ?? (statusCode === undefined || statusCode === 503 ? "unreachable" : "failed");

      throw Object.assign(new Error(t(key(said))), { statusCode, data: { code: data?.code, message: t(key(said)) } });
    }
  }

  const at = (name: string): string => encodeURIComponent(name);
  // The categories page holds every one the daemon keeps: it registers a handful, never past one page's most.
  const categories = async (): Promise<UnitCategory[]> => (await call<{ items: UnitCategory[] }>("/categories", READ, undefined, undefined, { limit: 200 })).items;

  async function state(): Promise<ResearchStateView> {
    const [held, listed] = await Promise.all([call<UnitState>("/state", READ), categories()]);

    return stateOf(held, listed);
  }

  return {
    state,
    async changeState(change: ResearchStateChange): Promise<ResearchStateView> {
      const held = await call<UnitState>("/state", STATE, "PATCH", change);

      return stateOf(held, await categories());
    },
    async addTopic(topic: ResearchNewTopic): Promise<ResearchStateView> {
      const { preset, ...rest } = topic;

      await call("/categories", TOPIC_ADD, "POST", { ...rest, ...(preset ? { preset } : {}), shape: "topic" });

      return await state();
    },
    async changeTopic(name: string, change: ResearchTopicChange): Promise<ResearchStateView> {
      await call(`/categories/${at(name)}`, TOPIC_CHANGE, "PATCH", change);

      return await state();
    },
    async removeTopic(name: string): Promise<ResearchStateView> {
      await call(`/categories/${at(name)}`, TOPIC_CHANGE, "DELETE");

      return await state();
    },
    async queue(query: Record<string, string | number>): Promise<ResearchQueuePage> {
      const page = await call<ResearchQueuePage>("/queue", READ, undefined, undefined, query);

      return { items: page.items.map(itemOf), more: page.more === true };
    },
    // A follow-up's refusals also speak of its parent: one the daemon does not hold, did not take, or that has
    // filed no document yet.
    async ask(ask: ResearchAsk): Promise<ResearchItem> {
      const follows = ask.followsItemId !== undefined || ask.followsDocumentId !== undefined;

      return itemOf(await call<ResearchItem>("/queue", follows ? FOLLOW : ASK, "POST", ask));
    },
    async changeItem(id: number, change: ResearchItemChange): Promise<ResearchItem> {
      const codes = "front" in change ? FRONT : change.state === "waiting" ? REASK : DISMISS;

      return itemOf(await call<ResearchItem>(`/queue/${id}`, codes, "PATCH", change));
    },
    async run(runId: number): Promise<ResearchRunDetail> {
      const [run, log] = await Promise.all([call<ResearchRunView>(`/research-runs/${runId}`, RUN), call<{ items: ResearchLogLine[] }>(`/research-runs/${runId}/log-lines`, RUN)]);

      return { run: runOf(run), lines: log.items.map((line) => ({ id: line.id, at: line.at, kind: line.kind, text: line.text })) };
    },
    async runMap(runId: number): Promise<ResearchRunMap> {
      const map = await call<ResearchRunMap>(`/research-runs/${runId}/map`, RUN_MAP);

      return {
        subject: map.subject,
        nodes: map.nodes.map((node) => ({ key: node.key, name: node.name, parent: node.parent ?? null, required: node.required === true, stands: node.stands === true })),
        links: map.links.map(presetLinkOf)
      };
    },
    async sources(): Promise<ResearchSource[]> {
      const sources: ResearchSource[] = [];
      let after: number | null = null;

      for (let page = 0; page < SOURCE_PAGES; page += 1) {
        const query: Record<string, number> = after === null ? { limit: 200 } : { limit: 200, after };
        const answered: { items: ResearchSource[]; more: boolean } = await call("/sources", FAILED, undefined, undefined, query);

        sources.push(...answered.items.map(sourceOf));

        if (answered.more !== true || answered.items.length === 0) break;

        after = answered.items.at(-1)?.id ?? null;
      }

      return sources;
    },
    async addSource(source: ResearchNewSource): Promise<ResearchSource> {
      return sourceOf(await call<ResearchSource>("/sources", SOURCE_ADD, "POST", source));
    },
    async changeSource(id: number, change: ResearchSourceChange): Promise<ResearchSource> {
      return sourceOf(await call<ResearchSource>(`/sources/${id}`, SOURCE_CHANGE, "PATCH", change));
    },
    async removeSource(id: number): Promise<void> {
      await call(`/sources/${id}`, SOURCE_CHANGE, "DELETE");
    },
    async presets(): Promise<ResearchPreset[]> {
      return (await call<{ items: ResearchPreset[] }>("/presets", FAILED)).items.map(presetOf);
    },
    async putPreset(name: string, preset: ResearchPresetPut): Promise<ResearchPreset> {
      return presetOf(await call<ResearchPreset>(`/presets/${at(name)}`, PRESET_PUT, "PUT", preset));
    },
    async removePreset(name: string): Promise<void> {
      await call(`/presets/${at(name)}`, PRESET_REMOVE, "DELETE");
    },
    async settings(): Promise<ResearchSettingsView> {
      return settingsOf(await call<UnitSettings>("/research-settings", SETTINGS));
    },
    async changeSettings(change: ResearchSettingsChange): Promise<ResearchSettingsView> {
      return settingsOf(await call<UnitSettings>("/research-settings", SETTINGS, "PUT", change));
    }
  };
}

/** The calls with the reader's own words, for a component's setup. */
export function useResearchCalls() {
  const { t } = useI18n();

  return researchCalls(t);
}
