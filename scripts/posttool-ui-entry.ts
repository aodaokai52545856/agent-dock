// Standalone browser smoke-test entry; not imported by the application.
import { createApp, h, ref } from "vue";
import Workspace from "../src/components/PostToolWorkspace.vue";
import "../src/styles/tokens.css";
import "../src/styles/global.css";

export function mount() {
  const active = ref(true);
  (window as unknown as { __posttoolActive: typeof active }).__posttoolActive =
    active;
  const app = createApp({ setup: () => () => h(Workspace, { active: active.value }) });
  app.mount("#app");
  return app;
}

export async function mountSettingsDrawer() {
  const { default: Drawer } = await import("../src/components/SettingsDrawer.vue");
  const { store } = await import("../src/lib/store");
  const { modal } = await import("../src/lib/modal");
  const node = document.createElement("div");
  document.body.append(node);
  const app = createApp({ render: () => h(Drawer, { open: true, settings: store.settings }) });
  app.directive("modal", modal);
  app.mount(node);
  return () => { app.unmount(); node.remove(); };
}
