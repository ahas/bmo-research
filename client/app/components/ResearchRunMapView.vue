<!-- A research run's mind map in its sheet , drawn as its result holds it now, a node
     the result still lacks marked. It is read again each time the run is. -->
<template>
  <section class="flex min-w-0 flex-col gap-2" aria-labelledby="research-run-map">
    <h3 id="research-run-map" class="text-sm font-semibold text-highlighted">{{ $t("research-presets.label.mind_map") }}</h3>

    <ResearchMapCanvas v-if="map !== null" :subject="map.subject" :nodes="drawing.nodes" :edges="drawing.edges" />

    <!-- A run with no map, or none written yet, answers that it has none, in the unit's own sentence. -->
    <EmptyState v-else-if="absent !== null" class="py-4" :text="absent" />

    <ReadFailure v-else-if="failure !== null" :failure="readFailure" :message="failureText(failure, $t('research-presets.error.map_read_failed'))" :reading="reading" @retry="void read()" />

    <SkeletonStatus v-else as="div" :label="$t('research-presets.status.map_loading')">
      <SkeletonBar class="h-112 w-full rounded-md" />
    </SkeletonStatus>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { researchCalls } from "../domain/calls";
import { failureText } from "bmo-ui/app/domain/errors";
import { useReadFailure } from "../domain/read-failure";
import { runMapDrawing } from "../domain/research-map";

import type { ResearchRunDetail, ResearchRunMap } from "../domain/shapes";

const props = defineProps<{
  // The run as it was last read.
  detail: ResearchRunDetail;
}>();

const { t } = useI18n();
const calls = researchCalls(t);

const map = ref<ResearchRunMap | null>(null);
const absent = ref<string | null>(null);
const failure = ref<unknown>(null);
const reading = ref(false);
// Which read is the latest, so an answer for a run since replaced is dropped.
let latest = 0;

const readFailure = useReadFailure({ failed: () => failure.value !== null });
const drawing = computed(() => (map.value === null ? { nodes: [], edges: [] } : runMapDrawing(map.value, t("research-presets.label.node_missing"))));

async function read(): Promise<void> {
  const asked = ++latest;

  reading.value = true;

  try {
    const answered = await calls.runMap(props.detail.run.runId);

    if (asked !== latest) return;

    map.value = answered;
    absent.value = null;
    failure.value = null;
  } catch (error) {
    if (asked !== latest) return;

    if ((error as { statusCode?: unknown }).statusCode === 404) {
      absent.value = failureText(error, t("research-presets.error.map_read_failed"));
      failure.value = null;
    } else {
      failure.value = error;
    }
  } finally {
    if (asked === latest) reading.value = false;
  }
}

watch(() => props.detail, (now, before) => {
  if (before !== undefined && now.run.runId !== before.run.runId) {
    map.value = null;
    absent.value = null;
    failure.value = null;
  }

  void read();
}, { immediate: true });
</script>
