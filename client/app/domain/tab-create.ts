// What a screen's open tab hands the tab row's add: what it adds, whether it can
// add now, and what a press does. A tab that adds nothing hands no label, and the row then stands no add.

export interface TabCreate {
  // What the tab adds, as the add's tooltip names it; absent or null where the tab adds nothing.
  addLabel?: string | null;
  // Whether the tab cannot add now, the add standing disabled.
  addDisabled?: boolean;
  // What a press does.
  openAdd?: () => void;
  // How many wait on each tab the open component draws, by the tab's key, shown beside its name.
  tabCounts?: Readonly<Record<string, number>>;
}

// The add mark the tab row's add stands as, the row's grey icon at every width.
export const TAB_ADD_ICON = "i-material-symbols-add";

/** A section's add as its heading or the head row draws it: what it adds, whether it can add now, and the press. */
export interface SectionAdd {
  label: string;
  disabled: boolean;
  open: () => void;
}

/** The add a section's exposed create hands, where it adds anything. */
export function sectionAdd(create: TabCreate | null | undefined): SectionAdd | null {
  const label = create?.addLabel ?? null;

  if (label === null) return null;

  return { label, disabled: create?.addDisabled ?? false, open: () => create?.openAdd?.() };
}
