<template>
  <!-- An owner's research presets: the one its researches take where they name none, and the console's lent table of
       its own and the shared ones. The host draws the heading. -->
  <section class="flex min-w-0 flex-col gap-3" :aria-label="$t('research-presets.title')">
    <ContentSkeleton v-if="list === null && !unread" list-class="flex flex-col" :label="$t('research-presets.status.reading')">
      <div class="flex min-h-12 items-center"><SkeletonLine width="w-40" /></div>
    </ContentSkeleton>
    <UFormField v-else-if="list !== null" :label="$t('research-presets.label.default')">
      <ChoiceSelect
        :model-value="list.default?.name ?? ''"
        :items="choices"
        :ui="PICKER_LIST"
        value-key="value"
        class="w-full"
        :loading="saving"
        :disabled="!props.editable || saving"
        @update:model-value="(value: string) => void choose(value)"
      />
    </UFormField>
    <EmptyState v-else-if="offer === null" :text="$t('research-presets.message.failed')" />
    <component :is="offer.component" v-if="offer !== null" :key="`${props.owner} ${version}`" :api="calls" :editable="props.editable" />
  </section>
</template>

<script setup lang="ts">
import { computed, inject, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import ChoiceSelect from "bmo-ui/app/components/ChoiceSelect.vue";
import ContentSkeleton from "bmo-ui/app/components/ContentSkeleton.vue";
import EmptyState from "bmo-ui/app/components/EmptyState.vue";
import SkeletonLine from "bmo-ui/app/components/SkeletonLine.vue";
import { useIsland } from "bmo-ui/app/domain/island";
import { relayCall } from "bmo-ui/app/domain/relay";

import { ownedPresets } from "../domain/presets";

import type { SelectMenuProps } from "@nuxt/ui";
import type { RelayOptions } from "bmo-ui/app/domain/relay";
import type { Component } from "vue";
import type { Call, OwnedPresets } from "../domain/presets";

// The dropped list held to the width of the field it drops from.
const PICKER_LIST: SelectMenuProps["ui"] = {
  content: "w-(--reka-combobox-trigger-width)",
  group: "w-full min-w-0",
  viewport: "overflow-x-hidden",
  itemLabel: "truncate"
};

const props = defineProps<{ owner: string; editable: boolean; stamp: string }>();

const { t } = useI18n();
const island = useIsland(t);
// The console's preset editor, lent under this key (bmo-web's `docs/web.md`, 「Lent editors」).
const offer = inject<{ component: Component } | null>("bmo-console-preset-editor", null);
const relay: Call = <T>(path: string, options?: Parameters<Call>[1]) => relayCall<T>("research-presets", path, options as RelayOptions);
const api = computed(() => ownedPresets(relay, props.owner));

const list = ref<OwnedPresets | null>(null);
const unread = ref(false);
const saving = ref(false);
const version = ref(0);

async function reread(): Promise<void> {
  const owner = props.owner;
  try {
    const read = await api.value.list();
    if (owner !== props.owner) return;
    list.value = read;
    unread.value = false;
  } catch {
    if (owner === props.owner) unread.value = true;
  }
}

watch(
  () => props.owner,
  () => (list.value = null)
);
watch(() => props.owner, () => void reread(), { immediate: true });
watch(() => props.stamp, () => void follow());

// The lent table reads on its own alone, so a list changed elsewhere draws it anew, unless a dialog stands that the drawing would drop.
let owed = false;
async function follow(): Promise<void> {
  const before = JSON.stringify(list.value);
  await reread();
  owed ||= before !== JSON.stringify(list.value);
  if (owed && document.querySelector('[role="dialog"], [role="alertdialog"]') === null) {
    owed = false;
    version.value += 1;
  }
}

const choices = computed(() => [
  { label: t("research-presets.label.shared_default"), value: "" },
  ...(list.value?.presets ?? []).map((one) => ({ label: one.name, value: one.name })),
  ...(list.value?.shared ?? []).map((one) => ({ label: `${one.name} · ${t("research-presets.label.shared")}`, value: one.name }))
]);

// The table's own calls, the default's choices read again after each change it makes.
const calls = computed(() => {
  const bound = api.value;
  const then = async <T>(done: Promise<T>): Promise<T> => {
    const answer = await done;
    void reread();
    return answer;
  };

  return {
    list: bound.list,
    put: (name: string, preset: object) => then(bound.put(name, preset)),
    remove: (name: string) => then(bound.remove(name)),
    setDefault: (name: string) => then(bound.setDefault(name))
  };
});

async function choose(value: string): Promise<void> {
  saving.value = true;
  try {
    await api.value.setDefault(value === "" ? null : value);
    island.say({ tone: "success", title: t("research-presets.message.saved") });
  } catch {
    island.say({ tone: "error", title: t("research-presets.message.save_failed") });
  }
  await reread();
  saving.value = false;
  // The table marks the default, so it reads again.
  version.value += 1;
}
</script>
