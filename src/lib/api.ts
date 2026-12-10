import { invoke } from "@tauri-apps/api/core";
import type { ConfigPreview, Monitor } from "./types";

export const getMonitors = () => invoke<Monitor[]>("get_monitors");

export const previewConfig = (monitors: Monitor[]) =>
  invoke<ConfigPreview>("preview_config", { monitors });
