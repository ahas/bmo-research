<!-- A node preset made from a file picked on the presets tab : the file's name, then
     either why it cannot be read, or what it holds and the name it is made under. The unit's put replaces a preset
     of the same name, so a name one holds is never sent. -->
<template>
  <SettingsDialog v-model:open="open" :title="$t('research-presets.title.preset_import')" :dirty="opened">
    <div class="flex min-w-0 flex-col gap-4">
      <p class="break-all text-sm text-muted" data-import-file>{{ props.picked?.fileName }}</p>

      <p v-if="fault !== null" role="alert" class="text-sm text-error" data-import-fault>{{ $t(FAULT_KEY[fault]) }}</p>

      <form v-else-if="file !== null" id="research-preset-import-form" class="flex min-w-0 flex-col gap-4" novalidate @submit.prevent="void save()">
        <p v-if="file.purpose !== ''" class="break-words text-sm text-highlighted" data-import-purpose>{{ file.purpose }}</p>
        <p class="text-sm tabular-nums text-muted" data-import-counts>{{ $t("research-presets.label.preset_file_counts", { nodes: countText(file.map.nodes.length), links: countText(file.map.links.length) }) }}</p>

        <UFormField required :label="$t('research-presets.common.label.name')" name="name" :error="nameError">
          <UInput v-model="name" class="w-full font-mono" :disabled="busy" :aria-label="$t('research-presets.common.label.name')" data-import-name />
        </UFormField>

        <p v-if="refusal !== null" role="alert" class="break-words text-sm text-error" data-import-refusal>{{ refusal }}</p>
      </form>
    </div>

    <template #footer="{ close }">
      <UButton :label="$t('common.action.cancel')" color="neutral" variant="ghost" :disabled="busy" @click="close()" />
      <UButton v-if="file !== null" type="submit" form="research-preset-import-form" :label="$t('research-presets.common.action.import')" :loading="busy" :disabled="busy || nameError !== undefined" data-import-submit />
    </template>
  </SettingsDialog>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { useOpenedWith } from "bmo-ui/app/domain/form-save";
import { countText } from "bmo-ui/app/domain/numbers";
import { PRESET_PUT_REFUSALS } from "../domain/preset-editor";
import { refusalOf, refusalText } from "../domain/refusal";
import { presetNameFault } from "../domain/research-map";

import type { PresetEditorApi } from "../domain/preset-editor";
import type { PresetFileRead } from "../domain/research-preset-file";
import type { FileFault } from "../domain/shared-file";

const FAULT_KEY: Record<FileFault, string> = {
  json: "research-presets.error.preset_file_json",
  format: "research-presets.error.preset_file_format",
  version: "research-presets.error.preset_file_version",
  shape: "research-presets.error.preset_file_shape"
};

const props = defineProps<{
  put: PresetEditorApi["put"];
  // The file picked, by its name, and what was read of it.
  picked: { fileName: string; read: PresetFileRead } | null;
  // The names the unit's presets hold, which a new one may not take.
  taken: readonly string[];
}>();

const open = defineModel<boolean>("open", { required: true });
const emit = defineEmits<{ imported: [] }>();

const { t } = useI18n();

const name = ref("");
const busy = ref(false);
const refusal = ref<string | null>(null);
// The list then holds the name too, which the dialog still closing must not say is taken.
const done = ref(false);

const file = computed(() => props.picked?.read.file ?? null);
const fault = computed(() => props.picked?.read.fault ?? null);

const opened = useOpenedWith(() => name.value, { open });

const nameError = computed(() => {
  if (done.value) return undefined;

  const held = presetNameFault(name.value, props.taken);

  return held === null ? undefined : t(held === "taken" ? "research-presets.error.preset_taken" : "research-presets.error.preset_name");
});

// A dialog opened again starts with the file's own name and no refusal.
watch(open, (standing) => {
  if (!standing) return;

  name.value = file.value?.name ?? "";
  refusal.value = null;
  done.value = false;
}, { immediate: true });

watch(name, () => {
  refusal.value = null;
});

async function save(): Promise<void> {
  const read = file.value;

  if (busy.value || read === null || nameError.value !== undefined) return;

  busy.value = true;
  refusal.value = null;

  try {
    await props.put(name.value, { purpose: read.purpose, map: read.map });

    await opened.take();
    done.value = true;
    open.value = false;
    emit("imported");
  } catch (error) {
    refusal.value = refusalText(refusalOf(error), PRESET_PUT_REFUSALS, t, t("research-presets.error.preset_import_failed"));
  } finally {
    busy.value = false;
  }
}
</script>
