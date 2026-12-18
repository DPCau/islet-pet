import type { HostId } from "./types";

export const HOST_LABEL: Record<HostId, string> = {
  claude_code: "Claude Code",
  codex: "Codex",
  workbuddy: "WorkBuddy",
  workbuddy_cli: "WorkBuddy CLI",
  gemini: "Gemini CLI",
  antigravity: "Antigravity",
  dsh: "DeepSeek Harness",
  generic: "通用",
};

export const HOST_IDS = Object.keys(HOST_LABEL) as HostId[];
