import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  HostDescriptor,
  HostId,
  InteractionAnswer,
  PetImage,
  PetPack,
  RuntimeInfo,
  SettingsPatch,
  SettingsView,
  WindowSnapshot,
} from "./types";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const api = {
  runtime: () => invoke<RuntimeInfo>("get_runtime_info"),
  snapshot: () => invoke<WindowSnapshot>("get_snapshot"),
  markRead: () => invoke<void>("mark_read"),
  answer: (eventId: string, answer: unknown) =>
    invoke<boolean>("answer_prompt", { eventId, answer }),
  answerInteraction: (interactionId: string, response: InteractionAnswer) =>
    invoke<void>("answer_interaction", { interactionId, response }),

  settings: () => invoke<SettingsView>("get_settings"),
  saveSettings: (patch: SettingsPatch) =>
    invoke<SettingsView>("save_settings", { patch }),

  islandSize: (width: number, height: number) =>
    invoke<void>("set_island_size", { width, height }),
  openSettings: () => invoke<void>("open_settings"),
  showIsland: () => invoke<void>("show_island"),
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
  setHost: (hostId: HostId, enabled: boolean) =>
    invoke<HostDescriptor>("set_host_enabled", { hostId, enabled }),
  hookCommand: () => invoke<string>("get_hook_command"),

  demo: (kind: string) => invoke<void>("emit_demo", { kind }),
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
