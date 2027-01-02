import { resolve } from "node:path";

import { defineConfig } from "wxt";

export default defineConfig({
  manifestVersion: 3,
  outDir: "dist",
  outDirTemplate: "{{browser}}",
  manifest: ({ browser }) => ({
    name: "국한문 렌즈",
    description: "국한문 혼용 페이지의 한자를 한글로 바꿔 보여 줍니다. 인터넷 연결 없이 동작합니다.",
    ...(browser === "firefox" && {
      browser_specific_settings: {
        gecko: {
          id: "gukhanmun-lens@chann.dev",
          strict_min_version: "153.0",
          data_collection_permissions: { required: ["none"] },
        },
      },
    }),
    ...(browser === "safari" && { browser_specific_settings: { safari: { strict_min_version: "18.4" } } }),
    ...(browser === "chrome" && { minimum_chrome_version: "120" }),
    permissions: ["activeTab", "scripting", "storage"],
    host_permissions: ["*://*/*"],
    action: { default_title: "한자를 한글로 바꾸기" },
    icons: { 128: "icon.png" },
    commands: { _execute_action: { suggested_key: { default: "Alt+Shift+H" } } },
    content_security_policy: {
      extension_pages:
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; style-src 'self'; img-src 'self' data:",
    },
  }),
  hooks: {
    "build:publicAssets": (_, files) => {
      files.push({ absoluteSrc: resolve("../../LICENSE"), relativeDest: "LICENSE" });
    },
  },
});
