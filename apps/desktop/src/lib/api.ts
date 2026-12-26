import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { FirmwareAction, FirmwareStatus } from "./deviceFirmware";
import type {
  BoardHandoff,
  DeviceDiscoveryView,
  DeviceLinkView,
  HostDescriptor,
  HostId,
  InteractionAnswer,
  IslandDisplay,
  IslandDisplaySettings,
  IslandPresentation,
  PetImage,
  PetPack,
  RuntimeInfo,
  SettingsPatch,
  SettingsView,
  GatekeeperStatus,
  UpdateInfo,
  UpdateProgress,
  WindowSnapshot,
} from "./types";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const nativeMacWindows = () => isTauri() && navigator.platform.startsWith("Mac");

export const api = {
  runtime: () => invoke<RuntimeInfo>("get_runtime_info"),
  checkForUpdates: () => invoke<UpdateInfo>("check_for_updates"),
  availableUpdate: () => invoke<UpdateInfo | null>("available_update"),
  installUpdate: (id: string) => invoke<void>("install_update", { id }),
  cancelUpdate: (id: string) => invoke<void>("cancel_update", { id }),
  openPkgDownload: (id: string) => invoke<void>("open_pkg_download", { id }),
  openSecuritySettings: () => invoke<void>("open_security_settings"),
  gatekeeperStatus: () => invoke<GatekeeperStatus>("get_gatekeeper_status"),
  setGatekeeperAllowAll: (allow: boolean) => invoke<GatekeeperStatus>("set_gatekeeper_allow_all", { allow, confirmed: true }),
  openReleases: (tag: string | null = null) => invoke<void>("open_releases", { tag }),
  snapshot: () => invoke<WindowSnapshot>("get_snapshot"),
  markRead: () => invoke<void>("mark_read"),
  answer: (eventId: string, answer: unknown) =>
    invoke<boolean>("answer_prompt", { eventId, answer }),
  openPromptSource: (eventId: string) => invoke<void>("open_prompt_source", { eventId }),
  answerInteraction: (interactionId: string, response: InteractionAnswer) =>
    invoke<void>("answer_interaction", { interactionId, response }),

  settings: () => invoke<SettingsView>("get_settings"),
  saveSettings: (patch: SettingsPatch) =>
    invoke<SettingsView>("save_settings", { patch }),

  islandSize: (width: number, height: number) =>
    invoke<void>("set_island_size", { width, height }),
  openSettings: () => invoke<void>("open_settings"),
  showIsland: (displayId?: string) => invoke<void>("show_island", { displayId }),
  islandPresentation: () => invoke<IslandPresentation>("get_island_presentation"),
  takeBoardHandoff: () => invoke<BoardHandoff | null>("take_board_handoff"),
  previewIslandMenu: (id: string) => invoke<void>("preview_island_menu", { id }),
  islandDisplays: () => invoke<IslandDisplay[]>("get_island_displays"),
  saveIslandDisplay: (id: string, display: IslandDisplaySettings, resetGeometry = false) =>
    invoke<SettingsView>("save_island_display", { id, display, resetGeometry }),
  hideIsland: () => invoke<void>("hide_island"),
  showPet: () => invoke<void>("show_pet"),
  hidePet: () => invoke<void>("hide_pet"),
  startPetDrag: () => invoke<void>("start_pet_drag"),
  savePetPosition: (x: number, y: number) =>
    invoke<void>("save_pet_position", { x, y }),

  pets: () => invoke<PetPack[]>("list_pets"),
  petImage: (petId: string) => invoke<PetImage>("get_pet_image", { petId }),
  openPetsDir: () => invoke<void>("open_pets_dir"),

  hosts: () => invoke<HostDescriptor[]>("list_hosts"),
  setHost: (hostId: HostId, enabled: boolean, interactive = false) =>
    invoke<HostDescriptor>("set_host_enabled", { hostId, enabled, interactive }),
  checkCodexCli: () => invoke<string>("check_codex_cli"),
  hookCommand: () => invoke<string>("get_hook_command"),

  demo: (kind: string) => invoke<void>("emit_demo", { kind }),

  deviceDiscovery: () => invoke<DeviceDiscoveryView>("get_device_discovery"),
  startDeviceDiscovery: () =>
    invoke<DeviceDiscoveryView>("start_device_discovery"),
  stopDeviceDiscovery: () =>
    invoke<DeviceDiscoveryView>("stop_device_discovery"),
  selectDiscoveredDevice: (id: string) =>
    invoke<DeviceDiscoveryView>("select_discovered_device", { id }),
  companionTrust: () => invoke<{ saved: boolean; confirmation: string | null }>("companion_trust"),
  confirmCompanion: (code: string) => invoke<void>("confirm_companion", { code }),
  forgetCompanion: () => invoke<void>("forget_companion"),
  deviceLink: () => invoke<DeviceLinkView>("get_device_link"),
  deviceFirmwareStatus: () => invoke<FirmwareStatus>("device_firmware_status"),
  deviceFirmwareAction: (action: FirmwareAction) =>
    invoke<FirmwareStatus>("device_firmware_action", { action }),
  connectSelectedDevice: () =>
    invoke<DeviceLinkView>("connect_selected_device"),
  disconnectDevice: () => invoke<DeviceLinkView>("disconnect_device"),
};

export function onSnapshot(
  handler: (snapshot: WindowSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<WindowSnapshot>("islet://snapshot", (event) => handler(event.payload));
}

export function onSettings(
  handler: (settings: SettingsView) => void,
): Promise<UnlistenFn> {
  return listen<SettingsView>("islet://settings", (event) => handler(event.payload));
}


export function onUpdateAvailable(handler: (info: UpdateInfo) => void): Promise<UnlistenFn> {
  return listen<UpdateInfo>("islet://update-available", (event) => handler(event.payload));
}

export function onUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<UnlistenFn> {
  return listen<UpdateProgress>("islet://update-progress", (event) => handler(event.payload));
}

export function onIslandPresentation(handler: (presentation: IslandPresentation) => void) {
  return listen<IslandPresentation>("islet://island-presentation", ({ payload }) => handler(payload));
}
