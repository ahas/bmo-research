<!-- A node preset made, or one changed : its name on making alone,
     its purpose, and its map drawn, with the chosen node's or link's fields beside it. Everything waits for the one
     save, which replaces the preset whole; whether it stands is the research unit's to say, and its refusal stands
     under the form. -->
<template>
  <SettingsDialog v-model:open="open" wide :title="title" :dirty="changes">
    <form id="research-preset-form" class="flex min-w-0 flex-col gap-4" novalidate @submit.prevent="void save()">
      <DialogTabs v-model="tab" :tabs="tabs" :refused="refused" :aria-label="$t('research-presets.common.aria.dialog_tabs')">
        <template #basic>
          <div class="flex min-w-0 flex-col gap-4" data-dialog-tab="basic">
            <div class="grid gap-4 sm:grid-cols-2">
              <UFormField required :label="$t('research-presets.common.label.name')" name="name" :error="nameError">
                <UInput v-model="draft.name" class="w-full font-mono" :disabled="props.preset !== null || busy" :aria-label="$t('research-presets.common.label.name')" data-preset-name />
              </UFormField>

              <UFormField :label="$t('research-presets.label.preset_purpose')" name="purpose">
                <UInput v-model="draft.purpose" class="w-full" :disabled="busy" :aria-label="$t('research-presets.label.preset_purpose')" />
              </UFormField>
            </div>
          </div>
        </template>
        <template #structure>
          <div class="flex min-w-0 flex-col gap-4" data-dialog-tab="structure">
            <div class="grid min-w-0 gap-4 sm:grid-cols-[minmax(0,1fr)_16rem]">
              <section class="flex min-w-0 flex-col gap-2" aria-labelledby="research-preset-map">
                <div class="flex items-center gap-2">
                  <h3 id="research-preset-map" class="me-auto text-sm font-semibold text-highlighted">{{ $t("research-presets.label.mind_map") }}</h3>
                  <UButton :label="$t('research-presets.action.node_add')" size="sm" color="neutral" variant="subtle" :disabled="busy" data-node-add @click="addNode()" />
                </div>

                <ResearchMapCanvas
                  :subject="$t('research-presets.label.subject')"
                  :nodes="mapNodes"
                  :edges="mapEdges"
                  :selected="selected"
                  editable
                  @select="(id: string | null) => (selected = id)"
                  @move="moveNode"
                  @connect="connect"
                />
              </section>

              <div ref="panel" class="flex min-w-0 flex-col gap-4" data-preset-panel>
                <template v-if="node !== null">
                  <UFormField required :label="$t('research-presets.label.node_key')" name="key" :error="keyError" :help="$t('research-presets.message.node_key_help')">
                    <UInput v-model="node.key" class="w-full font-mono" :disabled="busy" :aria-label="$t('research-presets.label.node_key')" data-node-key />
                  </UFormField>
                  <UFormField required :label="$t('research-presets.label.node_ko')" name="ko">
                    <UInput v-model="node.ko" class="w-full" :disabled="busy" :aria-label="$t('research-presets.label.node_ko')" data-node-ko />
                  </UFormField>
                  <UFormField required :label="$t('research-presets.label.node_en')" name="en">
                    <UInput v-model="node.en" class="w-full" :disabled="busy" :aria-label="$t('research-presets.label.node_en')" data-node-en />
                  </UFormField>
                  <UFormField required :label="$t('research-presets.label.node_holds')" name="holds">
                    <GrowingTextarea v-model="node.holds" :rows="3" :disabled="busy" :aria-label="$t('research-presets.label.node_holds')" data-node-holds />
                  </UFormField>
                  <SettingsRow class="py-0!" :label="$t('research-presets.label.node_optional')" :description="$t('research-presets.message.node_optional_help')">
                    <USwitch :aria-label="$t('research-presets.label.node_optional')" v-model="node.optional" :disabled="busy" data-node-optional />
                  </SettingsRow>

                  <div v-if="nodeLinks.length > 0" class="flex min-w-0 flex-col gap-1">
                    <p class="text-sm font-medium text-highlighted">{{ $t("research-presets.label.preset_links") }}</p>
                    <UButton
                      v-for="one in nodeLinks"
                      :key="one.id"
                      :label="one.text"
                      size="sm"
                      color="neutral"
                      variant="soft"
                      class="w-full justify-start"
                      data-node-link
                      @click="selected = one.id"
                    />
                  </div>

                  <div class="flex justify-end">
                    <UButton :label="$t('research-presets.common.action.delete')" size="sm" color="error" variant="ghost" :disabled="busy" data-node-delete @click="removeNode(node.id)" />
                  </div>
                </template>

                <template v-else-if="link !== null">
                  <p class="break-words text-sm text-highlighted">{{ endsText(link) }}</p>
                  <UFormField :hint="$t('research-presets.common.label.optional')" :label="$t('research-presets.label.link_label')" name="label">
                    <UInput v-model="link.label" class="w-full" :disabled="busy" :aria-label="$t('research-presets.label.link_label')" data-link-label />
                  </UFormField>
                  <div class="flex justify-end">
                    <UButton :label="$t('research-presets.common.action.delete')" size="sm" color="error" variant="ghost" :disabled="busy" data-link-delete @click="removeLink(link.id)" />
                  </div>
                </template>

                <EmptyState v-else class="py-4" :text="$t('research-presets.status.map_unselected')" />
              </div>
            </div>
          </div>
        </template>
      </DialogTabs>

      <p v-if="refusal !== null" role="alert" class="break-words text-sm text-error">{{ refusal }}</p>
    </form>

    <template #footer="{ close }">
      <UButton :label="$t('common.action.cancel')" color="neutral" variant="ghost" :disabled="busy" @click="close()" />
      <UButton type="submit" form="research-preset-form" :label="$t(props.preset === null ? 'research-presets.common.action.add' : 'common.action.save')" :loading="busy" :disabled="busy || !ready" />
    </template>
  </SettingsDialog>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { useOpenedWith } from "bmo-ui/app/domain/form-save";
import { PRESET_PUT_REFUSALS } from "../domain/preset-editor";
import { refusalOf, refusalText } from "../domain/refusal";
import { SUBJECT_ID, draftOf, mapComplete, nodeComplete, nodeKeyFault, presetNameFault, putOf, withLink, withNewNode, withoutNode } from "../domain/research-map";

import type { ResearchPreset } from "../domain/shapes";
import type { PresetEditorApi } from "../domain/preset-editor";
import type { DraftLink, MapEdge, MapNode, PresetDraft } from "../domain/research-map";

const props = defineProps<{
  // The preset changed, or null for one made.
  preset: ResearchPreset | null;
  put: PresetEditorApi["put"];
  // The map a new preset opens with, and its purpose where it copies another.
  start: ResearchPreset["map"];
  purpose?: string;
  // The names the unit's presets hold, which a new one may not take.
  taken: readonly string[];
}>();

const open = defineModel<boolean>("open", { required: true });
const emit = defineEmits<{ saved: [] }>();

const { t } = useI18n();

const opening = (): PresetDraft => draftOf(props.preset ?? { name: "", purpose: props.purpose ?? "", map: props.start });

const draft = ref<PresetDraft>(opening());
const selected = ref<string | null>(null);
const busy = ref(false);
const refusal = ref<string | null>(null);
const panel = useTemplateRef<HTMLElement>("panel");

const changes = useOpenedWith(() => draft.value, { open });

const title = computed(() => (props.preset === null ? t("research-presets.title.preset_add") : t("research-presets.title.preset_edit", { name: props.preset.name })));
const node = computed(() => draft.value.nodes.find((one) => one.id === selected.value) ?? null);
const link = computed(() => draft.value.links.find((one) => one.id === selected.value) ?? null);

const nameError = computed(() => {
  if (props.preset !== null || draft.value.name === "") return undefined;

  const fault = presetNameFault(draft.value.name, props.taken);

  return fault === null ? undefined : t(fault === "taken" ? "research-presets.error.preset_taken" : "research-presets.error.preset_name");
});
const keyError = computed(() => {
  if (node.value === null || node.value.key === "") return undefined;

  const fault = nodeKeyFault(draft.value, node.value);

  return fault === null ? undefined : t(fault === "taken" ? "research-presets.error.node_key_taken" : "research-presets.error.node_key");
});

const ready = computed(() => {
  if (!mapComplete(draft.value)) return false;

  return props.preset === null ? presetNameFault(draft.value.name, props.taken) === null : changes.dirty.value;
});

const nameOf = (id: string): string => {
  const one = draft.value.nodes.find((held) => held.id === id);

  return one?.ko || one?.key || "—";
};
const endsText = (one: DraftLink): string => {
  const ends = `${nameOf(one.from)} → ${nameOf(one.to)}`;

  return one.label.trim() === "" ? ends : `${ends} · ${one.label.trim()}`;
};

const nodeLinks = computed(() => draft.value.links.filter((one) => one.from === selected.value || one.to === selected.value).map((one) => ({ id: one.id, text: endsText(one) })));

const mapNodes = computed(() =>
  draft.value.nodes.map((one): MapNode => {
    const complete = nodeComplete(draft.value, one);

    return {
      id: one.id,
      title: one.ko || one.key,
      note: !complete ? t("research-presets.label.node_incomplete") : one.optional ? t("research-presets.label.node_optional") : null,
      tone: complete ? "plain" : "faulty",
      x: one.x,
      y: one.y
    };
  })
);
const mapEdges = computed((): MapEdge[] => [
  ...draft.value.nodes.map((one): MapEdge => ({ id: `b:${one.id}`, from: SUBJECT_ID, to: one.id, label: "", kind: "branch" })),
  ...draft.value.links.map((one): MapEdge => ({ id: one.id, from: one.from, to: one.to, label: one.label, kind: "link" }))
]);

const tab = ref("basic");
const tabs = computed(() => [
  { value: "basic", label: t("research-presets.common.label.tab_basic"), fields: ["name"] },
  { value: "structure", label: t("research-presets.common.label.tab_structure"), fields: ["key"] }
]);
const refused = computed(() => [...(nameError.value === undefined ? [] : ["name"]), ...(keyError.value === undefined ? [] : ["key"])]);

watch(open, (opened) => {
  if (!opened) return;

  draft.value = opening();
  tab.value = "basic";
  selected.value = null;
  refusal.value = null;
});

// On a phone the fields stand under the map, so what was chosen on it is brought into view.
watch(selected, async (chosen) => {
  if (chosen === null) return;

  await nextTick();
  panel.value?.scrollIntoView({ block: "nearest" });
});

function addNode(): void {
  const added = withNewNode(draft.value);

  draft.value = added.draft;
  selected.value = added.id;
}

function moveNode(id: string, x: number, y: number): void {
  draft.value = { ...draft.value, nodes: draft.value.nodes.map((one) => (one.id === id ? { ...one, x, y } : one)) };
}

function connect(from: string, to: string): void {
  const linked = withLink(draft.value, from, to);

  if (linked === null) return;

  draft.value = linked.draft;
  selected.value = linked.id;
}

function removeNode(id: string): void {
  draft.value = withoutNode(draft.value, id);
  selected.value = null;
}

function removeLink(id: string): void {
  draft.value = { ...draft.value, links: draft.value.links.filter((one) => one.id !== id) };
  selected.value = null;
}

async function save(): Promise<void> {
  if (!ready.value) return;

  busy.value = true;
  refusal.value = null;

  try {
    await props.put(draft.value.name, putOf(draft.value));

    emit("saved");
    open.value = false;
  } catch (error) {
    refusal.value = refusalText(refusalOf(error), PRESET_PUT_REFUSALS, t, t("research-presets.error.preset_save_failed"));
  } finally {
    busy.value = false;
  }
}
</script>
