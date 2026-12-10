import { invoke } from "@tauri-apps/api/core";
import type { ConfigPreview, LidStatus, Monitor, Settings } from "./types";

export const getMonitors = () => invoke<Monitor[]>("get_monitors");

export const previewConfig = (monitors: Monitor[]) =>
  invoke<ConfigPreview>("preview_config", { monitors });

export const lidStatus = () => invoke<LidStatus>("lid_status");

export const setLidMode = (enabled: boolean) =>
  invoke<LidStatus>("set_lid_mode", { enabled });

export const getSettings = () => invoke<Settings>("get_settings");

export const saveSettings = (settings: Settings) =>
  invoke<Settings>("save_settings", { settings });
