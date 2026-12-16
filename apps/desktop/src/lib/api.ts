import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSnapshot,
  HostDescriptor,
  HostId,
  PetImage,
  PetPack,
  RuntimeInfo,
  Settings,
} from "./types";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const api = {
  runtime: () => invoke<RuntimeInfo>("get_runtime_info"),
  snapshot: () => invoke<AppSnapshot>("get_snapshot"),
  markRead: () => invoke<void>("mark_read"),
  answer: (eventId: string, answer: unknown) =>
    invoke<boolean>("answer_prompt", { eventId, answer }),

  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) =>
    invoke<Settings>("save_settings", { settings }),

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
  handler: (snapshot: AppSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<AppSnapshot>("islet://snapshot", (event) => handler(event.payload));
}

export function onSettings(
  handler: (settings: Settings) => void,
): Promise<UnlistenFn> {
  return listen<Settings>("islet://settings", (event) => handler(event.payload));
}
