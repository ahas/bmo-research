<template>
  <!-- A dialog's body in tabs : the tab row and one panel to a tab, each drawn by
       the slot named by its value. Every panel stays mounted and they stand in one place, so what was typed is kept; a
       hidden one still takes its room up to what the dialog can show, so the foot stays where it is from tab to tab
       and no tab scrolls far past its own end. A dialog that is only
       read draws a panel once its tab is first opened and gives each its own height. A refused save opens the tab
       holding what was refused and marks it, and one the browser finds invalid opens the tab holding the first such
       control. The row is left out where there is one tab. -->
  <div v-if="props.tabs.length > 1" ref="row" :class="['sticky z-10 -mx-4 h-10 shrink-0 bg-default px-2', props.flush ? 'top-0' : '-top-4 first:-mt-4', TAB_ROW_LINE]">
    <UTabs v-bind="$attrs" v-model="tab" :items="[...props.tabs]" :content="false" color="neutral" variant="link" size="sm" :ui="TAB_ROW_UI">
      <template #trailing="{ item }">
        <UBadge v-if="item.badge !== undefined" color="neutral" variant="outline" size="sm" :label="item.badge" />
        <span v-if="refusedIn(item)" role="img" class="inline-flex shrink-0" :aria-label="$t('research-presets.common.aria.refused_tab')" data-tab-refused>
          <UIcon name="i-material-symbols-error-outline" class="size-4 text-error" />
        </span>
      </template>
    </UTabs>
  </div>

  <div ref="panels" class="grid min-w-0 shrink-0 scroll-mt-10 grid-cols-[minmax(0,1fr)]" @invalid.capture="openInvalid">
    <template v-for="one in props.tabs" :key="one.value">
      <div
        v-if="!props.reading || opened.has(one.value)"
        class="col-start-1 row-start-1 min-w-0"
        :class="one.value === shown ? '' : props.reading ? 'hidden' : 'invisible max-h-[calc(100dvh-12rem)] overflow-hidden'"
        :data-dialog-panel="one.value"
      >
        <slot :name="one.value" />
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { TAB_ROW_LINE, TAB_ROW_UI } from "bmo-ui/app/domain/tabs";

interface DialogTab {
  value: string;
  label: string;
  badge?: number;
  // The names of the fields, or blocks of fields, its panel holds, as a refusal names them.
  fields?: readonly string[];
}

defineOptions({ inheritAttrs: false });

const props = withDefaults(defineProps<{ tabs: readonly DialogTab[]; refused?: readonly string[]; reading?: boolean; flush?: boolean }>(), {
  refused: () => [],
  reading: false,
  // Whether the body around it pads no top, as a settings section's does.
  flush: false
});
const tab = defineModel<string>({ required: true });

const row = useTemplateRef<HTMLElement>("row");
const panels = useTemplateRef<HTMLElement>("panels");

const shown = computed(() => (props.tabs.some((one) => one.value === tab.value) ? tab.value : props.tabs[0]?.value));

const opened = reactive(new Set<string>());

watch(shown, (now) => now !== undefined && opened.add(now), { immediate: true });

// A panel left scrolled past its head is brought back to it under the row.
watch(shown, () => {
  if (row.value === null || panels.value === null) return;
  if (panels.value.getBoundingClientRect().top < row.value.getBoundingClientRect().bottom) panels.value.scrollIntoView({ block: "start" });
}, { flush: "post" });

function refusedIn(item: unknown): boolean {
  return (item as DialogTab).fields?.some((name) => props.refused.includes(name)) === true;
}

// The browser says nothing about a control it cannot focus, so the tab of the one it would focus is opened first.
function openInvalid(event: Event): void {
  const control = event.target as HTMLInputElement;
  const first = control.form?.querySelector(":invalid:not(fieldset)") ?? control;
  const holding = first.closest<HTMLElement>("[data-dialog-panel]")?.dataset.dialogPanel;

  if (holding !== undefined) tab.value = holding;
}

// A name refused anew opens its tab; one that stays refused leaves the reader where they are.
watch(
  () => props.refused,
  (now, before) => {
    const fresh = now.filter((name) => !before.includes(name));
    const holding = props.tabs.find((one) => one.fields?.some((name) => fresh.includes(name)));

    if (holding !== undefined) tab.value = holding.value;
  }
);
</script>
