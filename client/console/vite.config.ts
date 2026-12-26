import { join } from "node:path";
import { fileURLToPath } from "node:url";

import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { consoleBundle } from "bmo-ui/bundle/console-bundle.js";
import { layerComponent, libraryComponent, readWords, wordsAsset } from "bmo-ui/bundle/console-parts.js";
import AutoImport from "unplugin-auto-import/vite";
import Components from "unplugin-vue-components/vite";
import { defineConfig } from "vite";

// The served bundle's build, on bmo-ui's bundle build (bmo-ui's `docs/console-bundles.md`, "The layer a
// bundle is built on"): the screen and the panel as one browser module, the utility classes it uses as one stylesheet, the
// language pack as one words object and the layer the bundle is built on, all written into `dist/`, which the
// daemon's console face answers under its manifest. The same sources are typechecked as a Nuxt project, so what
// a Nuxt build supplies without an import is imported here.

const root = fileURLToPath(new URL("..", import.meta.url));

const WORDS = readWords(join(root, "i18n"));

export default defineConfig({
  root,
  // A library build leaves this standing, and a library the screen carries reads it in a browser that has no `process`.
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  resolve: { alias: { "#build": join(root, ".nuxt") } },
  plugins: [
    consoleBundle({ name: "research-presets", words: WORDS }),
    AutoImport({ imports: ["vue", { "nuxt/app": ["useAppConfig", "useAsyncData", "useRuntimeConfig"], "vue-router": ["useRoute", "useRouter"], "vue-i18n": ["useI18n"] }], dts: false }),
    Components({ dirs: [join(root, "app/components")], resolvers: [libraryComponent, layerComponent], dts: false }),
    vue(),
    tailwindcss(),
    wordsAsset(WORDS)
  ],
  build: {
    outDir: join(root, "dist"),
    emptyOutDir: true,
    lib: { entry: join(root, "console/bundle.ts"), formats: ["es"], fileName: () => "bundle.js", cssFileName: "bundle" }
  }
});
