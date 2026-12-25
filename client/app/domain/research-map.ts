// The research screen's mind maps: where the nodes of one stand around its subject,
// where a line between two of them starts and ends, what the canvas draws for a preset being edited and for a run's
// map, and the preset the editor's draft is saved as.

import type { ResearchPreset, ResearchPresetPut, ResearchRunMap } from "./shapes";

export interface Point {
  x: number;
  y: number;
}

export interface Box extends Point {
  width: number;
  height: number;
}

/** A node as the canvas draws it around the subject, placed by its top left corner. */
export interface MapNode extends Point {
  id: string;
  title: string;
  // A word under the title, for a node that has something to say of itself.
  note: string | null;
  tone: "plain" | "missing" | "faulty";
}

/** A line of the canvas: a branch from what a node hangs under, or a link with what it says of the two. */
export interface MapEdge {
  id: string;
  from: string;
  to: string;
  label: string;
  kind: "branch" | "link";
}

/** The id the canvas gives the subject, which no node of a draft or of a run's map takes. */
export const SUBJECT_ID = "subject";

// The size of a node's card as the canvas draws it, which the places are worked out for.
export const NODE_WIDTH = 120;
export const NODE_HEIGHT = 56;

// How far out each ring stands, wider down than across so a map fits a phone held upright, and how many cards a
// ring of that size takes for each step of depth before it is drawn wider.
const RING = { x: 140, y: 220 };
const RING_HOLDS = 7;
const NEW_NODE_GAP = 40;

const cardAt = (centre: Point): Point => ({ x: Math.round(centre.x - NODE_WIDTH / 2), y: Math.round(centre.y - NODE_HEIGHT / 2) });

/** Where the subject's card stands: the middle every map is drawn around. */
export const SUBJECT_PLACE: Point = cardAt({ x: 0, y: 0 });

/**
 * A place for each item on rings around the subject, one ring to a depth, the first at the top: an item's branches
 * share the part of the circle the item was given, by how many ends each has. An item whose parent is not among them,
 * or that hangs in a circle, hangs under the subject.
 */
export function radialPlaces(items: readonly { id: string; parent: string | null }[]): Map<string, Point> {
  const ids = new Set(items.map((item) => item.id));
  const parents = new Map(items.map((item) => [item.id, item.parent !== null && ids.has(item.parent) ? item.parent : null]));

  for (const { id } of items) {
    const seen = new Set<string>();

    for (let above = parents.get(id) ?? null; above !== null && !seen.has(above); above = parents.get(above) ?? null) {
      if (above === id) {
        parents.set(id, null);
        break;
      }

      seen.add(above);
    }
  }

  const under = (parent: string | null): string[] => items.filter((item) => parents.get(item.id) === parent).map((item) => item.id);
  const ends = (id: string): number => Math.max(1, under(id).reduce((sum, child) => sum + ends(child), 0));
  const places = new Map<string, Point>();
  const depthOf = (id: string): number => {
    const above = parents.get(id) ?? null;

    return above === null ? 1 : depthOf(above) + 1;
  };
  const depths = items.map((item) => depthOf(item.id));
  const reach = (depth: number): number => depth * Math.max(1, depths.filter((one) => one === depth).length / (RING_HOLDS * depth));

  function spread(children: readonly string[], from: number, span: number, depth: number): void {
    const total = children.reduce((sum, child) => sum + ends(child), 0);
    let start = from;

    for (const child of children) {
      const share = (span * ends(child)) / total;
      const angle = start + share / 2;

      places.set(child, cardAt({ x: Math.cos(angle) * RING.x * reach(depth), y: Math.sin(angle) * RING.y * reach(depth) }));
      spread(under(child), start, share, depth + 1);
      start += share;
    }
  }

  const roots = under(null);
  // Turned back by half the first one's share, so the first stands straight up.
  const first = roots.length === 0 ? 0 : (Math.PI * ends(roots[0]!)) / roots.reduce((sum, root) => sum + ends(root), 0);

  spread(roots, -Math.PI / 2 - first, Math.PI * 2, 1);

  return places;
}

/** Where the straight line from a box's middle toward a point leaves the box. */
export function borderPoint(box: Box, toward: Point): Point {
  const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  const dx = toward.x - middle.x;
  const dy = toward.y - middle.y;

  if (dx === 0 && dy === 0) return middle;

  const scale = Math.min(box.width / 2 / Math.abs(dx), box.height / 2 / Math.abs(dy));

  return { x: middle.x + dx * scale, y: middle.y + dy * scale };
}

/** A node being edited. Its `id` is the editor's own, so its key may be written over while its links hold. */
export interface DraftNode extends Point {
  id: string;
  key: string;
  ko: string;
  en: string;
  holds: string;
  optional: boolean;
}

/** A link being edited, between two nodes by their ids. */
export interface DraftLink {
  id: string;
  from: string;
  to: string;
  label: string;
}

export interface PresetDraft {
  name: string;
  purpose: string;
  nodes: DraftNode[];
  links: DraftLink[];
}

// The names a preset and a node's key may take (bmo-research's `docs/api.md`, 「presets」).
const SLUG = /^[a-z0-9-]+$/;

/** A preset as the editor opens it, a node never placed standing where the rings put it. */
export function draftOf(preset: Pick<ResearchPreset, "name" | "purpose" | "map">): PresetDraft {
  const places = radialPlaces(preset.map.nodes.map((node) => ({ id: node.key, parent: null })));
  const nodes = preset.map.nodes.map((node, at): DraftNode => {
    const place = places.get(node.key)!;

    return { id: `n${at}`, key: node.key, ko: node.ko, en: node.en, holds: node.holds, optional: node.optional, x: node.x ?? place.x, y: node.y ?? place.y };
  });
  const idOf = new Map(nodes.map((node) => [node.key, node.id]));
  const links = preset.map.links.flatMap((link, at): DraftLink[] => {
    const from = idOf.get(link.from);
    const to = idOf.get(link.to);

    return from === undefined || to === undefined ? [] : [{ id: `l${at}`, from, to, label: link.label }];
  });

  return { name: preset.name, purpose: preset.purpose, nodes, links };
}

const nextId = (prefix: string, items: readonly { id: string }[]): string => `${prefix}${items.reduce((most, item) => Math.max(most, Number(item.id.slice(1)) + 1), 0)}`;

/** An empty node added below every other, so it covers none. */
export function withNewNode(draft: PresetDraft): { draft: PresetDraft; id: string } {
  const id = nextId("n", draft.nodes);
  const lowest = draft.nodes.reduce((most, node) => Math.max(most, node.y), SUBJECT_PLACE.y);
  const node: DraftNode = { id, key: "", ko: "", en: "", holds: "", optional: false, x: SUBJECT_PLACE.x, y: lowest + NODE_HEIGHT + NEW_NODE_GAP };

  return { draft: { ...draft, nodes: [...draft.nodes, node] }, id };
}

/** A link drawn from one node to another: the new one, or the one already running that way; null from a node to itself. */
export function withLink(draft: PresetDraft, from: string, to: string): { draft: PresetDraft; id: string } | null {
  const holds = (id: string): boolean => draft.nodes.some((node) => node.id === id);

  if (from === to || !holds(from) || !holds(to)) return null;

  const standing = draft.links.find((link) => link.from === from && link.to === to);

  if (standing !== undefined) return { draft, id: standing.id };

  const id = nextId("l", draft.links);

  return { draft: { ...draft, links: [...draft.links, { id, from, to, label: "" }] }, id };
}

/** A node taken out with every link to or from it. */
export function withoutNode(draft: PresetDraft, id: string): PresetDraft {
  return { ...draft, nodes: draft.nodes.filter((node) => node.id !== id), links: draft.links.filter((link) => link.from !== id && link.to !== id) };
}

/** Why a name cannot stand for a new preset: its shape, or a preset already holding it. */
export function presetNameFault(name: string, taken: readonly string[]): "shape" | "taken" | null {
  if (!SLUG.test(name)) return "shape";

  return taken.includes(name) ? "taken" : null;
}

/** Why a node's key cannot be saved: its shape, or another node holding it. */
export function nodeKeyFault(draft: PresetDraft, node: DraftNode): "shape" | "taken" | null {
  if (!SLUG.test(node.key)) return "shape";

  return draft.nodes.some((other) => other.id !== node.id && other.key === node.key) ? "taken" : null;
}

/** Whether a node holds everything the unit asks of one. */
export function nodeComplete(draft: PresetDraft, node: DraftNode): boolean {
  return nodeKeyFault(draft, node) === null && [node.ko, node.en, node.holds].every((text) => text.trim() !== "");
}

/** Whether the unit would take the draft's map: a node or more, each complete. */
export function mapComplete(draft: PresetDraft): boolean {
  return draft.nodes.length > 0 && draft.nodes.every((node) => nodeComplete(draft, node));
}

/** The preset the draft is saved as, its nodes in their order and its links by their nodes' keys. */
export function putOf(draft: PresetDraft): ResearchPresetPut {
  const keys = new Map(draft.nodes.map((node) => [node.id, node.key]));

  return {
    purpose: draft.purpose.trim(),
    map: {
      nodes: draft.nodes.map(({ key, ko, en, holds, optional, x, y }) => ({ key, ko: ko.trim(), en: en.trim(), holds: holds.trim(), optional, x, y })),
      links: draft.links.map((link) => ({ from: keys.get(link.from)!, to: keys.get(link.to)!, label: link.label.trim() }))
    }
  };
}

/** A run's map as the canvas draws it: each node placed by what it hangs under, and marked where the result lacks it. */
export function runMapDrawing(map: ResearchRunMap, missing: string): { nodes: MapNode[]; edges: MapEdge[] } {
  const places = radialPlaces(map.nodes.map((node) => ({ id: node.key, parent: node.parent })));
  const keys = new Set(map.nodes.map((node) => node.key));
  const idOf = (key: string): string => `k:${key}`;
  const nodes = map.nodes.map((node): MapNode => ({
    id: idOf(node.key),
    title: node.name,
    note: node.stands ? null : missing,
    tone: node.stands ? "plain" : "missing",
    ...places.get(node.key)!
  }));
  const branches = map.nodes.map((node): MapEdge => ({
    id: `b:${node.key}`,
    from: node.parent !== null && keys.has(node.parent) ? idOf(node.parent) : SUBJECT_ID,
    to: idOf(node.key),
    label: "",
    kind: "branch"
  }));
  const links = map.links
    .filter((link) => keys.has(link.from) && keys.has(link.to))
    .map((link, at): MapEdge => ({ id: `l:${at}`, from: idOf(link.from), to: idOf(link.to), label: link.label, kind: "link" }));

  return { nodes, edges: [...branches, ...links] };
}
