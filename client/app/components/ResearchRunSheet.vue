<template>
  <!-- An item's research run in a sheet over the queue : where its item came from, its
       facts, the question it was asked, its mind map and its log oldest first, read again on a clock while the run has
       not closed. -->
  <USlideover v-model:open="open" :title="props.title" :description="$t('research-presets.title.run')">
    <template #close="{ ui }">
      <ShellClose :class="ui.close()" @close="open = false" />
    </template>

    <template #body>
      <div class="flex min-w-0 flex-col gap-4">
        <ResearchOriginLine v-if="props.origin !== null" :origin="props.origin" />

        <ReadFailure :failure="readFailure" :message="failureText(failure, $t('research-presets.error.run_read_failed'))" :reading="reading" @retry="void read()" />

        <SkeletonStatus v-if="detail === null && failure === null" as="div" class="flex flex-col gap-1" :label="$t('research-presets.status.run_loading')">
          <SkeletonLine v-for="n in 6" :key="n" :width="n % 2 === 0 ? 'w-2/3' : 'w-1/2'" />
        </SkeletonStatus>

        <template v-if="detail !== null">
          <dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 text-sm">
            <template v-for="fact in facts" :key="fact.label">
              <dt class="text-muted">{{ fact.label }}</dt>
              <dd class="min-w-0 break-words tabular-nums text-highlighted">{{ fact.value }}</dd>
            </template>

            <template v-if="documentLink !== null">
              <dt class="text-muted">{{ $t("research-presets.label.document") }}</dt>
              <dd class="min-w-0">
                <a :href="documentLink" target="_blank" rel="noopener noreferrer" class="break-all text-primary underline-offset-2 hover:underline">
                  {{ documentLink }}<span class="sr-only"> {{ $t("research-presets.common.aria.opens_new_tab") }}</span>
                </a>
              </dd>
            </template>

            <template v-if="detail.run.error !== null">
              <dt class="text-muted">{{ $t("research-presets.label.run_error") }}</dt>
              <dd class="min-w-0 break-words text-error">{{ detail.run.error }}</dd>
            </template>
          </dl>

          <section class="flex min-w-0 flex-col gap-1" aria-labelledby="research-run-query">
            <h3 id="research-run-query" class="text-sm font-semibold text-highlighted">{{ $t("research-presets.label.query") }}</h3>
            <p class="whitespace-pre-wrap break-words rounded-md bg-elevated p-3 text-sm text-toned">{{ detail.run.query }}</p>
          </section>

          <ResearchRunMapView :detail="detail" />

          <section class="flex min-w-0 flex-col gap-2" :aria-label="$t('research-presets.aria.log')">
            <EmptyState v-if="detail.lines.length === 0" :text="$t('research-presets.status.no_log')" />

            <ol v-else class="flex flex-col gap-2">
              <li v-for="line in detail.lines" :key="line.id" class="flex min-w-0 flex-col gap-1 border-b border-default pb-2 last:border-b-0">
                <div class="flex items-center gap-2">
                  <span class="text-xs tabular-nums text-muted">{{ formatTime(toUnixSeconds(line.at)) }}</span>
                  <UBadge :color="logKindLook($t, line.kind).color" variant="subtle" size="sm" :label="logKindLook($t, line.kind).label" />
                </div>
                <p class="whitespace-pre-wrap break-words text-sm text-toned">{{ line.text }}</p>
              </li>
            </ol>
          </section>
        </template>
      </div>
    </template>
  </USlideover>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { researchCalls } from "../domain/calls";
import { failureText } from "bmo-ui/app/domain/errors";
import { countText } from "bmo-ui/app/domain/numbers";
import { formatStamp, formatTime, toUnixSeconds } from "bmo-ui/app/domain/time";
import { useReadFailure } from "../domain/read-failure";
import { usePolling } from "../domain/polling";
import { logKindLook, openableAddress, outcomeLabel, profileLabel, runOpen, runStateLabel } from "../domain/research";

import type { ResearchOrigin, ResearchRunDetail } from "../domain/shapes";

const props = defineProps<{
  // The research run the sheet shows, null where none is chosen.
  runId: number | null;
  // The item the run was asked for, the sheet's title.
  title: string;
  // Where that item came from, null where none is chosen.
  origin: ResearchOrigin | null;
}>();

const open = defineModel<boolean>("open", { required: true });

const { t } = useI18n();
const calls = researchCalls(t);

// How often an open run and its log are read again while the run has not closed.
const POLL_MS = 3_000;

const detail = ref<ResearchRunDetail | null>(null);
const failure = ref<unknown>(null);
const reading = ref(false);
// Which read is the latest, so an answer for a run since replaced is dropped.
let latest = 0;

const readFailure = useReadFailure({ failed: () => failure.value !== null });

async function read(): Promise<void> {
  const runId = props.runId;

  if (runId === null) return;

  const asked = ++latest;

  reading.value = true;

  try {
    const answered = await calls.run(runId);

    if (asked !== latest) return;

    detail.value = answered;
    failure.value = null;
  } catch (error) {
    if (asked === latest) failure.value = error;
  } finally {
    if (asked === latest) reading.value = false;
  }
}

// A run opened is read afresh, its place held until the answer lands.
watch([open, () => props.runId], ([opened]) => {
  if (!opened) return;

  detail.value = null;
  failure.value = null;
  void read();
}, { immediate: true });

usePolling(() => {
  if (open.value && document.visibilityState === "visible" && !reading.value && (detail.value === null || runOpen(detail.value.run.state))) void read();
}, POLL_MS);

const documentLink = computed(() => openableAddress(detail.value?.run.link ?? null));

const facts = computed(() => {
  const run = detail.value?.run;

  if (run === undefined) return [];

  const stamp = (at: number | null) => (at === null ? "—" : formatStamp(toUnixSeconds(at)));

  return [
    { label: t("research-presets.label.depth"), value: profileLabel(t, run.key) },
    { label: t("research-presets.label.state"), value: runStateLabel(t, run.state) },
    ...(run.outcome === null ? [] : [{ label: t("research-presets.label.outcome"), value: outcomeLabel(t, run.outcome) }]),
    { label: t("research-presets.label.road"), value: `${run.provider} · ${run.model}` },
    { label: t("research-presets.label.started"), value: stamp(run.startedAt) },
    { label: t("research-presets.label.closes"), value: stamp(run.closesAt) },
    { label: t("research-presets.label.finished"), value: stamp(run.finishedAt) },
    { label: t("research-presets.label.branches"), value: countText(run.branches) }
  ];
});
</script>
