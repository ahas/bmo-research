<!-- A research's mind map drawn : the subject in the middle, a card to each node, a
     solid line for what a node hangs under and a dashed arrow for a link. It pans and zooms under a finger and leaves
     the wheel to what it stands in. Where it is edited, a card is dragged to place it and pressed to choose it, a link
     is drawn from the mark under a card to another card, by dragging or by pressing one and then the other, and a
     link is chosen by its label. -->
<template>
  <div class="research-map h-112 w-full overflow-hidden rounded-md border border-default bg-default" :class="{ linking }" data-research-map>
    <VueFlow
      :id="flowId"
      :nodes="flowNodes"
      :edges="flowEdges"
      :min-zoom="0.3"
      :max-zoom="1.6"
      :nodes-draggable="props.editable"
      :nodes-connectable="props.editable"
      :nodes-focusable="false"
      :edges-focusable="false"
      :elements-selectable="false"
      :connect-on-click="props.editable"
      :zoom-on-scroll="false"
      :prevent-scrolling="false"
      :zoom-on-double-click="false"
      :delete-key-code="null"
      @connect="(connection) => emit('connect', connection.source, connection.target)"
      @node-drag-stop="({ node }) => emit('move', node.id, Math.round(node.position.x), Math.round(node.position.y))"
      @edge-click="({ edge }) => chooseEdge(edge.id)"
      @pane-click="choosePane()"
    >
      <template #node-subject="{ data }">
        <div class="flex w-30 min-h-14 items-center justify-center rounded-lg bg-primary px-2 py-1 text-center text-sm font-semibold break-words text-inverted" data-map-subject>
          {{ data.title }}
          <Handle type="source" :position="Position.Bottom" :connectable="false" class="map-anchor" />
        </div>
      </template>

      <template #node-card="{ id, data }">
        <div class="relative w-30">
          <Handle type="target" :position="Position.Top" :connectable-start="false" class="map-target" />

          <component
            :is="props.editable ? 'button' : 'div'"
            :type="props.editable ? 'button' : undefined"
            class="flex min-h-14 w-full flex-col items-center justify-center rounded-lg border bg-elevated px-2 py-1 text-center text-sm break-words"
            :class="[CARD_TONES[data.tone as MapNode['tone']], props.editable && 'cursor-pointer hover:bg-accented active:bg-accented', props.selected === id && 'ring-2 ring-primary']"
            :aria-pressed="props.editable ? props.selected === id : undefined"
            data-map-node
            @click="emit('select', id)"
          >
            <span :class="data.title === '' ? 'text-muted' : 'text-highlighted'">{{ data.title || "—" }}</span>
            <span v-if="data.note !== null" class="block" :class="data.tone === 'faulty' ? 'text-error' : 'text-muted'">{{ data.note }}</span>
          </component>

          <UTooltip v-if="props.editable" :text="$t('research-presets.aria.link_handle', { name: data.title })">
            <Handle type="source" :position="Position.Bottom" class="map-dot" :aria-label="$t('research-presets.aria.link_handle', { name: data.title })">
              <UIcon name="i-material-symbols-add-link" class="pointer-events-none size-4" />
            </Handle>
          </UTooltip>
          <Handle v-else type="source" :position="Position.Bottom" class="map-anchor" />
        </div>
      </template>

      <template #edge-joined="edge">
        <BaseEdge
          :id="edge.id"
          :path="joint(edge).path"
          :label="edge.data.label"
          :label-x="joint(edge).x"
          :label-y="joint(edge).y"
          label-show-bg
          :label-bg-padding="[6, 4]"
          :label-bg-border-radius="4"
          :marker-end="edge.data.kind === 'link' ? edge.markerEnd : undefined"
          :interaction-width="props.editable ? 28 : 0"
          :class="[edge.data.kind === 'link' && 'map-link', edge.data.kind === 'link' && props.editable && 'map-pick', props.selected === edge.id && 'map-chosen']"
        />
      </template>
    </VueFlow>
  </div>
</template>

<script setup lang="ts">
import "@vue-flow/core/dist/style.css";

import { BaseEdge, Handle, MarkerType, Position, VueFlow, useVueFlow } from "@vue-flow/core";
import { NODE_HEIGHT, NODE_WIDTH, SUBJECT_ID, SUBJECT_PLACE, borderPoint } from "../domain/research-map";

import type { EdgeProps } from "@vue-flow/core";
import type { MapEdge, MapNode } from "../domain/research-map";

const props = defineProps<{
  subject: string;
  nodes: readonly MapNode[];
  edges: readonly MapEdge[];
  editable?: boolean;
  // The node or the link chosen, by its id.
  selected?: string | null;
}>();

const emit = defineEmits<{ select: [id: string | null]; move: [id: string, x: number, y: number]; connect: [from: string, to: string] }>();

const CARD_TONES: Record<MapNode["tone"], string> = {
  plain: "border-default",
  missing: "border-dashed border-accented",
  faulty: "border-error"
};

const flowId = useId();
const { connectionStartHandle, connectionClickStartHandle, viewport, fitView, setCenter, onNodesInitialized } = useVueFlow(flowId);

const linking = computed(() => connectionStartHandle.value !== null || connectionClickStartHandle.value !== null);

const flowNodes = computed(() => [
  { id: SUBJECT_ID, type: "subject", position: { ...SUBJECT_PLACE }, draggable: false, data: { title: props.subject } },
  ...props.nodes.map((node) => ({ id: node.id, type: "card", position: { x: node.x, y: node.y }, data: { title: node.title, note: node.note, tone: node.tone } }))
]);

const flowEdges = computed(() =>
  props.edges.map((edge) => ({
    id: edge.id,
    type: "joined",
    source: edge.from,
    target: edge.to,
    markerEnd: MarkerType.ArrowClosed,
    data: { label: edge.label, kind: edge.kind }
  }))
);

// A line from one card's edge to the other's, along the line between their middles.
function joint({ sourceNode, targetNode }: EdgeProps): { path: string; x: number; y: number } {
  const [from, to] = [sourceNode, targetNode].map((node) => ({ ...node.computedPosition, ...node.dimensions }));
  const start = borderPoint(from!, { x: to!.x + to!.width / 2, y: to!.y + to!.height / 2 });
  const end = borderPoint(to!, { x: from!.x + from!.width / 2, y: from!.y + from!.height / 2 });

  // The library draws no label at a coordinate of zero.
  return { path: `M ${start.x},${start.y} L ${end.x},${end.y}`, x: (start.x + end.x) / 2 || 0.01, y: (start.y + end.y) / 2 || 0.01 };
}

function chooseEdge(id: string): void {
  if (props.editable && props.edges.some((edge) => edge.id === id && edge.kind === "link")) emit("select", id);
}

// A press on the empty canvas chooses nothing and gives up a link begun by a press.
function choosePane(): void {
  connectionClickStartHandle.value = null;
  emit("select", null);
}

// Fitted as its cards are first measured, never so far out that the words are drawn under twelve pixels; what stands
// past the edge is panned to. A card added and chosen is brought to the middle instead.
onNodesInitialized(() => {
  const chosen = props.nodes.find((node) => node.id === props.selected);

  if (chosen === undefined) void fitView({ padding: 0.02, minZoom: 0.86, maxZoom: 1 });
  else void setCenter(chosen.x + NODE_WIDTH / 2, chosen.y + NODE_HEIGHT / 2, { zoom: viewport.value.zoom });
});
</script>

<style>
/* A finger on the map moves the map or draws on it, never the sheet or the dialog around it. */
.research-map {
  touch-action: none;
}

.research-map .vue-flow__edge-path {
  stroke: var(--ui-border-accented);
  stroke-width: 1.5;
}

.research-map .vue-flow__edge-path.map-link {
  stroke: var(--ui-text-muted);
  stroke-dasharray: 5 4;
}

.research-map .vue-flow__edge-path.map-chosen {
  stroke: var(--ui-primary);
  stroke-width: 2.5;
}

.research-map .vue-flow__edge-text {
  fill: var(--ui-text);
  font-size: 14px;
}

.research-map .vue-flow__edge-textbg {
  fill: var(--ui-bg);
}

.research-map .vue-flow__edge:has(.map-pick) {
  cursor: pointer;
}

.research-map .vue-flow__edge:has(.map-pick):hover .vue-flow__edge-textbg,
.research-map .vue-flow__edge:has(.map-pick):active .vue-flow__edge-textbg {
  fill: var(--ui-bg-accented);
}

.research-map .vue-flow__arrowhead polyline {
  stroke: var(--ui-text-muted);
  fill: var(--ui-text-muted);
}

.research-map .vue-flow__handle.map-anchor {
  opacity: 0;
  pointer-events: none;
}

/* A card takes a link anywhere on it, only while one is being drawn, so it is dragged the rest of the time. */
.research-map .vue-flow__handle.map-target {
  top: 0;
  left: 0;
  width: 100%;
  height: 100%;
  transform: none;
  border: 0;
  border-radius: var(--ui-radius);
  background: transparent;
  pointer-events: none;
}

.research-map.linking .vue-flow__handle.map-target {
  z-index: 1;
  pointer-events: all;
}

.research-map .vue-flow__handle.map-dot {
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 2;
  bottom: -14px;
  width: 28px;
  height: 28px;
  border: 1px solid var(--ui-border-accented);
  border-radius: 9999px;
  background: var(--ui-bg);
  color: var(--ui-text-muted);
  cursor: crosshair;
}

.research-map .vue-flow__handle.map-dot::after {
  content: "";
  position: absolute;
  inset: -8px;
}

.research-map .vue-flow__handle.map-dot:active {
  background: var(--ui-bg-accented);
}

.research-map .vue-flow__handle.map-dot:hover,
.research-map .vue-flow__handle.map-dot.connecting {
  color: var(--ui-primary);
  border-color: var(--ui-primary);
}
</style>
