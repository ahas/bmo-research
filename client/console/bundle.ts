import PresetsPanel from "../app/components/PresetsPanel.vue";

import "./screens.css";

import type { ConsoleBundleModule } from "bmo-ui/shared/console-manifest";

// The console bundle's module (bmo-ui's `docs/console-bundles.md`): no screen of its own, and the one panel the
// daemon's manifest names.
const bundle: ConsoleBundleModule = {
  routes: [],
  panels: { presets: PresetsPanel }
};

export default bundle;
