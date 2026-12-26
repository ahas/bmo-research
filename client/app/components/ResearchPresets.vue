<!-- The node presets a research's mind map starts from, one row each, with a preset made, changed, saved to a file, imported from one and taken away. A shared
     preset in an owner's list is read and copied and nothing else. The section carries no head. -->
<template>
  <section class="flex min-w-0 flex-col gap-3" :aria-label="$t('research-presets.label.tab_presets')" data-research-presets>
    <div v-if="props.editable" class="flex justify-end gap-2">
      <UButton v-if="!props.hostAdds" :label="$t('research-presets.title.preset_add')" size="sm" :disabled="!data" data-preset-add @click="openAdd()" />
      <UButton :label="$t('research-presets.common.action.import')" size="sm" color="neutral" variant="subtle" :loading="status === 'pending'" :disabled="!data" data-preset-import @click="chooser?.click()" />
      <input ref="chooser" type="file" accept=".json,application/json" hidden :aria-label="$t('research-presets.common.action.import')" data-preset-file @change="pick" />
    </div>

    <ReadFailure v-if="error && !data" :failure="readFailure" :message="refusalText(refusalOf(error), {}, $t, $t('research-presets.error.presets_read_failed'))" :reading="status === 'pending'" @retry="refresh()" />

    <DataTableSkeleton v-else-if="!data" :headers="tableHeaders(columns)" :rows="2" :label="$t('research-presets.status.presets_loading')" />

    <EmptyState v-else-if="rows.length === 0" class="py-4" :text="$t('research-presets.status.no_presets')" />

    <DataTable v-else :data="rows" :columns="columns">
      <template #name-cell="{ row }">
        <span :class="CELL_TEXT" class="ps-4">
          <span class="flex flex-wrap items-center gap-2">
            <span class="font-mono text-highlighted">{{ row.original.name }}</span>
            <UBadge v-if="sharedNames.has(row.original.name)" :label="$t('research-presets.label.preset_shared')" size="sm" color="neutral" variant="subtle" data-preset-shared />
            <UBadge v-if="row.original.name === data?.default?.name" :label="$t('research-presets.label.preset_default')" size="sm" color="primary" variant="subtle" data-preset-default />
          </span>
          <span class="block max-w-64 whitespace-normal break-words text-sm text-muted">{{ row.original.purpose }}</span>
        </span>
      </template>

      <template #nodes-cell="{ row }">
        <span :class="CELL_TEXT" class="tabular-nums text-highlighted">{{ countText(row.original.map.nodes.length) }}</span>
      </template>

      <template #links-cell="{ row }">
        <span :class="CELL_TEXT" class="tabular-nums text-highlighted">{{ countText(row.original.map.links.length) }}</span>
      </template>

      <template #actions-cell="{ row }">
        <span :class="CELL_TEXT" class="flex-row items-center justify-end gap-1 pe-4">
          <UTooltip v-if="props.editable && props.api.setDefault && row.original.name !== data?.default?.name" :text="$t('research-presets.action.preset_make_default')">
            <UButton
              size="xs"
              color="neutral"
              variant="ghost"
              icon="i-material-symbols-star-outline"
              :loading="defaulting === row.original.name"
              :aria-label="$t('research-presets.aria.default_preset_named', { name: row.original.name })"
              @click="void makeDefault(row.original)"
            />
          </UTooltip>
          <UTooltip v-if="props.editable && sharedNames.has(row.original.name)" :text="$t('research-presets.action.preset_copy')">
            <UButton size="xs" color="neutral" variant="ghost" icon="i-material-symbols-content-copy-outline" :aria-label="$t('research-presets.aria.copy_preset_named', { name: row.original.name })" @click="openDialog(null, row.original)" />
          </UTooltip>
          <UTooltip :text="$t('research-presets.common.action.export')">
            <UButton size="xs" color="neutral" variant="ghost" icon="i-material-symbols-download" :aria-label="$t('research-presets.aria.export_preset_named', { name: row.original.name })" @click="exportFile(row.original)" />
          </UTooltip>
          <UTooltip v-if="props.editable && !sharedNames.has(row.original.name)" :text="$t('research-presets.common.action.edit')">
            <UButton size="xs" color="neutral" variant="ghost" icon="i-material-symbols-edit-outline" :aria-label="$t('research-presets.aria.edit_preset_named', { name: row.original.name })" @click="openDialog(row.original)" />
          </UTooltip>
          <UTooltip v-if="props.editable && !sharedNames.has(row.original.name)" :text="$t('research-presets.common.action.delete')">
            <UButton
              size="xs"
              color="neutral"
              variant="ghost"
              icon="i-material-symbols-delete-outline"
              :loading="removing === row.original.name"
              :aria-label="$t('research-presets.aria.delete_preset_named', { name: row.original.name })"
              @click="void remove(row.original)"
            />
          </UTooltip>
        </span>
      </template>
    </DataTable>

    <ResearchPresetDialog v-model:open="dialogOpen" :put="props.api.put" :preset="editing" :start="start" :purpose="copied?.purpose" :taken="taken" @saved="refresh()" />
    <ResearchPresetImportDialog v-model:open="importing" :put="props.api.put" :picked="picked" :taken="taken" @imported="refresh()" />
  </section>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { tableHeaders } from "bmo-ui/app/domain/column-widths";
import { useIsland } from "bmo-ui/app/domain/island";
import { countText } from "bmo-ui/app/domain/numbers";
import { askQuestion } from "bmo-ui/app/domain/question";
import { CELL_TEXT } from "bmo-ui/app/domain/settings-cells";
import { downloadJson } from "../domain/download";
import { useReadFailure } from "../domain/read-failure";
import { PRESET_REMOVE_REFUSALS } from "../domain/preset-editor";
import { refusalOf, refusalText } from "../domain/refusal";
import { parsePresetFile, presetFileName, presetFileOf } from "../domain/research-preset-file";

import type { ResearchPreset } from "../domain/shapes";
import type { TableColumn } from "@nuxt/ui";
import type { PresetEditorApi } from "../domain/preset-editor";
import type { PresetFileRead } from "../domain/research-preset-file";

// The preset a research takes where none is named, whose map a new preset opens with.
const DEFAULT_PRESET = "default";

const props = defineProps<{
  api: PresetEditorApi;
  // Whether the reader may change what the list holds; a shared preset in an owner's list is never changed.
  editable: boolean;
  // Whether the host holds the add, which the section then leaves out.
  hostAdds?: boolean;
}>();

const { t } = useI18n();
const island = useIsland(t);

const { data, error, refresh, status } = useAsyncData(`research-presets:${useId()}`, () => props.api.list(), { lazy: true, server: false });
const readFailure = useReadFailure({ failed: () => Boolean(error.value) });

const removing = ref<string | null>(null);
const defaulting = ref<string | null>(null);
const copied = ref<ResearchPreset | null>(null);
const dialogOpen = ref(false);
const editing = ref<ResearchPreset | null>(null);
const chooser = useTemplateRef<HTMLInputElement>("chooser");
const importing = ref(false);
const picked = ref<{ fileName: string; read: PresetFileRead } | null>(null);
const rows = computed(() => [...(data.value?.presets ?? []), ...(data.value?.shared ?? [])]);
const sharedNames = computed(() => new Set(data.value?.shared.map((one) => one.name)));
const taken = computed(() => rows.value.map((one) => one.name));

const start = computed<ResearchPreset["map"]>(() => copied.value?.map ?? rows.value.find((one) => one.name === DEFAULT_PRESET)?.map ?? { nodes: [], links: [] });

const columns = computed<TableColumn<ResearchPreset>[]>(() => [
  { accessorKey: "name", header: t("research-presets.common.label.name") },
  { id: "nodes", header: t("research-presets.label.preset_nodes") },
  { id: "links", header: t("research-presets.label.preset_links") },
  { id: "actions", header: "" }
]);

function openDialog(preset: ResearchPreset | null, copy: ResearchPreset | null = null): void {
  editing.value = preset;
  copied.value = copy;
  dialogOpen.value = true;
}

// A new preset, from the add the tab row holds, once the names taken are known.
function openAdd(): void {
  openDialog(null);
}

defineExpose({ openAdd, loaded: computed(() => Boolean(data.value)) });

function exportFile(preset: ResearchPreset): void {
  downloadJson(presetFileName(preset.name), presetFileOf(preset));
}

async function pick(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];

  // Emptied, so the same file picked again is read again.
  input.value = "";

  if (file === undefined) return;

  const read = parsePresetFile(await file.text());

  // The list is read again first, since a put under a name made since would replace that preset.
  await refresh();

  if (!data.value) return;

  picked.value = { fileName: file.name, read };
  importing.value = true;
}

// A preset taken away once its dialog is answered; the unit refuses the default and one a category still names.
async function remove(preset: ResearchPreset): Promise<void> {
  const agreed = await askQuestion({ title: t("research-presets.message.preset_delete_confirm"), item: preset.name, confirm: t("research-presets.common.action.delete") });

  if (!agreed) return;

  removing.value = preset.name;

  try {
    await props.api.remove(preset.name);
    await refresh();
  } catch (failure) {
    island.say({ tone: "error", title: t("research-presets.error.preset_delete_failed"), description: refusalText(refusalOf(failure), PRESET_REMOVE_REFUSALS, t, "") });
  } finally {
    removing.value = null;
  }
}

async function makeDefault(preset: ResearchPreset): Promise<void> {
  defaulting.value = preset.name;

  try {
    await props.api.setDefault?.(preset.name);
    await refresh();
  } catch (failure) {
    island.say({ tone: "error", title: t("research-presets.error.preset_default_failed"), description: refusalText(refusalOf(failure), {}, t, "") });
  } finally {
    defaulting.value = null;
  }
}
</script>
