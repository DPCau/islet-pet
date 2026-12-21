export type FirmwareAction = "start" | "pause" | "resume" | "activate" | "cancel";
export type FirmwarePhase =
  | "idle"
  | "preparing"
  | "transferring"
  | "paused"
  | "verifying"
  | "ready"
  | "activating"
  | "completed"
  | "cancelled"
  | "failed";

export interface FirmwareStatus {
  board: string;
  layout: string;
  currentVersion: string;
  targetVersion: string;
  phase: FirmwarePhase;
  progress: number;
  reason: string | null;
  actions: FirmwareAction[];
}

const PHASE_LABEL: Record<FirmwarePhase, string> = {
  idle: "等待开始",
  preparing: "正在准备",
  transferring: "正在传输",
  paused: "传输已暂停",
  verifying: "正在校验",
  ready: "等待确认激活",
  activating: "正在激活",
  completed: "模拟更新完成",
  cancelled: "模拟更新已取消",
  failed: "模拟更新失败",
};

export const FIRMWARE_ACTION_LABEL: Record<FirmwareAction, string> = {
  start: "开始模拟",
  pause: "暂停",
  resume: "继续传输",
  activate: "确认模拟激活",
  cancel: "取消模拟",
};

export function firmwareDetails(status: FirmwareStatus, t: import("./i18n").Translator = (key, ...args) => key.replace(/\{(\d+)\}/g, (_, i) => String(args[Number(i)]))) {
  const progress = status.phase === "transferring" || status.phase === "paused"
    ? ` · ${status.progress}%`
    : "";
  const orientation = status.layout === "landscape" ? t("横屏") : status.layout;
  return {
    title: t(PHASE_LABEL[status.phase]) + progress,
    version: t("{0} · {1} · 当前 {2} → 目标 {3}", status.board, orientation, status.currentVersion, status.targetVersion),
  };
}
