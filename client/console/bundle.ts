import PresetsPanel from "../app/components/PresetsPanel.vue";
import ResearchPage from "../app/pages/research.vue";

import "./screens.css";

import type { ConsoleBundleModule } from "bmo-ui/shared/console-manifest";

// The console bundle's module (bmo-ui's `docs/console-bundles.md`): the research screen and the one panel the
// daemon's manifest names.
const bundle: ConsoleBundleModule = {
  routes: [{ path: "/research", name: "research", component: ResearchPage, meta: { consoleTitleBar: true } }],
  panels: { presets: PresetsPanel }
};

export default bundle;
