export type HostId =
  | "claude_code"
  | "codex"
  | "workbuddy"
  | "workbuddy_cli"
  | "gemini"
  | "antigravity"
  | "dsh"
  | "generic";

export type Surface = "cli" | "desktop" | "ide";

export type EventKind =
  | "session.started"
  | "session.ended"
  | "prompt.submitted"
  | "activity.started"
  | "activity.finished"
  | "permission.requested"
  | "question.requested"
  | "progress.updated"
  | "turn.completed"
  | "turn.cancelled"
  | "turn.failed"
  | "notice"
  | "heartbeat";

export type SessionStatus =
  | "idle"
  | "working"
  | "waiting_input"
  | "waiting_permission"
  | "failed"
  | "ended";

export interface PromptOption {
  label: string;
  description?: string;
  value?: string;
}

export interface PendingPrompt {
  titleGenerated?: boolean;
  questionGenerated?: boolean;
  optionsGenerated?: boolean;
  eventId: string;
  kind: EventKind;
  title: string;
  question: string;
  options: PromptOption[];
  multiSelect: boolean;
  allowOther: boolean;
  createdAt: number;
  timeoutMs: number;
  host: HostId;
  sessionId: string;
}

export type InteractionKind = "question" | "permission";

export type InteractionState =
  | "pending"
  | "answered"
  | "confirmed"
  | "cancelled"
  | "expired"
  | "failed";

export interface InteractionOption {
  label: string;
  description?: string;
}

export interface InteractionQuestion {
  id: string;
  header?: string;
  question: string;
  detail?: string;
  options: InteractionOption[];
  multiSelect: boolean;
  allowOther: boolean;
}

export interface InteractionPermission {
  toolName: string;
  reason?: string;
}

export interface Interaction {
  id: string;
  host: HostId;
  sessionId: string;
  title?: string;
  kind: InteractionKind;
  questions: InteractionQuestion[];
  permission?: InteractionPermission;
  state: InteractionState;
  createdAt: number;
  expiresAt: number;
}

export interface InteractionAnswerItem {
  id: string;
  selected: string[];
  custom?: string;
}

export type InteractionAnswer =
  | { answers: InteractionAnswerItem[] }
  | { decision: "allow-once" | "reject" };

export interface Session {
  activityGenerated?: boolean;
  messageGenerated?: boolean;
  id: string;
  host: HostId;
  surface: Surface;
  title?: string;
  cwd?: string;
  status: SessionStatus;
  activity?: string;
  progress?: number;
  message?: string;
  pending?: PendingPrompt;
  startedAt: number;
  lastEventAt: number;
  ended: boolean;
}

export type PetMood = "idle" | "working" | "waiting" | "celebrating" | "failed";

export interface PetView {
  bubbleGenerated?: boolean;
  mood: PetMood;
  animation: string;
  bubble?: string;
  host?: HostId;
}

export interface ActivityItem {
  textGenerated?: boolean;
  id: string;
  ts: number;
  host: HostId;
  sessionId: string;
  kind: EventKind;
  text: string;
  title?: string;
}

export interface AppSnapshot {
  revision: number;
  sessions: Session[];
  interactions: Interaction[];
  activeSessionId?: string;
  recent: ActivityItem[];
  pet: PetView;
  unread: number;
  generatedAt: number;
}

/** The desktop IPC routes share one capture order within the app process. */
export interface WindowSnapshot extends AppSnapshot {
  captureSequence: number;
  demoSessionId?: string;
  replyablePrompts?: string[];
  islandStatus?: IslandStatus;
}

export interface IslandStatusGroup {
  count?: number | null;
  label: string;
  meta: string;
  hosts: HostId[];
}

export interface IslandStatus {
  work: IslandStatusGroup | null;
  pending: IslandStatusGroup | null;
  pendingIds: [HostId, string, string][];
  fallback: IslandStatusGroup;
}

export interface RuntimeInfo {
  port: number;
  token: string;
  dataDir: string;
  version: string;
  ingressUrl: string;
}

export interface IslandDisplaySettings {
  visible?: boolean | null;
  expandMode?: "hover" | "click" | null;
  width?: number | null;
  adaptiveWidth?: boolean | null;
  minWidth?: number | null;
  maxWidth?: number | null;
  shrinkDelayMs?: number | null;
  menuEnterDelayMs?: number | null;
  menuExitDelayMs?: number | null;
  menuMoveMs?: number | null;
  menuGap?: number | null;
  height?: number | null;
  offset?: number | null;
  radius?: number | null;
  wing?: number | null;
  down?: number | null;
}

interface DisplayRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface IslandDisplay {
  id: string;
  name: string;
  frame: DisplayRect;
  bar: number;
  camera: DisplayRect | null;
  main: boolean;
  builtIn: boolean;
}

export type IslandMotion = "spring" | "reduced" | "off";
export type IslandDismissMode = "outsideClick" | "button";

export interface IslandPresentation {
  revision: number;
  motion: IslandMotion;
  open: boolean;
  attached: boolean;
  headerHeight: number;
  cameraLeft: number;
  cameraRight: number;
}

export type Locale = "en" | "zh-CN" | "zh-TW" | "ja";
export type Language = "system" | Locale;

export type Appearance = "auto" | "light" | "dark";

export type UpdateChannel = "stable" | "preview";

export type UpdateProxy =
  | { mode: "system" }
  | { mode: "direct" }
  | { mode: "manual"; address: string };

export interface UpdateInfo {
  version: string;
  preview: boolean;
  available: boolean;
  id: string;
  channel: UpdateChannel;
  hasPkg: boolean;
  installable: boolean;
  reason?: string | null;
  notes?: string | null;
}

export interface UpdateProgress {
  id: string;
  phase: "checking" | "waiting" | "downloading" | "verifying" | "installing" | "finished";
  downloaded: number;
  total: number | null;
  message?: string | null;
}

export interface GatekeeperStatus {
  supported: boolean;
  enabled: boolean | null;
  message: string;
}

export interface Settings {
  language: Language;
  systemLanguage: Locale;
  appearance: Appearance;
  updateProxy: UpdateProxy;
  updateChannel: UpdateChannel;
  autoUpdateCheck: boolean;
  lastUpdateCheckMs: number | null;
  dockVisible: boolean;
  menuBarIcon: boolean;
  islandEnabled: boolean;
  petEnabled: boolean;
  petId: string;
  petScale: number;
  petBubbleFontSize: number;
  petStatusFontSize: number;
  reducedMotion: boolean;
  soundEnabled: boolean;
  islandTopOffset: number;
  islandIdleHidden?: boolean;
  islandDismissMode: IslandDismissMode;
  islandMotion: IslandMotion;
  islandFollowSystemMotion: boolean;
  islandDisableMotionOnLowPower: boolean;
  islandShowAgentIcons: boolean;
  islandIconHosts: HostId[];
  islandRotationSeconds: number;
  islandDisplays?: Record<string, IslandDisplaySettings>;
  petX: number | null;
  petY: number | null;
  ingressPort: number;
  codexAppServerInteractions: boolean;
}

export type SettingsPatch = Partial<Omit<Settings, "petX" | "petY" | "islandDisplays" | "lastUpdateCheckMs" | "systemLanguage">>;

export interface SettingsView extends Settings {
  revision: number;
}

export interface DiscoveredDevice {
  id: string;
  name: string | null;
  rssi: number | null;
  verified: boolean;
}

export interface SelectedDevice {
  id: string;
  name: string | null;
  verified: boolean;
}

export interface DeviceDiscoveryView {
  scanning: boolean;
  devices: DiscoveredDevice[];
  selectedDevice: SelectedDevice | null;
  error: string | null;
}

export type DeviceLinkState =
  | "disconnected"
  | "connecting"
  | "awaitingPairing"
  | "connected"
  | "error";

export interface DeviceLinkView {
  state: DeviceLinkState;
  deviceId: string | null;
  deviceName: string | null;
  verified: boolean;
  error: string | null;
}

export interface HostCapabilities {
  approval: boolean;
  toolGate: boolean;
  answer: boolean;
  notify: boolean;
  observe: boolean;
}

export interface HostDescriptor {
  id: HostId;
  name: string;
  surfaces: string[];
  detected: boolean;
  installed: boolean;
  configPath?: string;
  status: string;
  note?: string;
  events: string[];
  capabilities: HostCapabilities;
  interactive: boolean;
  lastSeen: number | null;
  probeOk: boolean;
  preflight: {
    exists: boolean;
    readable: boolean;
    writable: boolean;
    valid: boolean;
    disabled: boolean | null;
    current: boolean;
    approvalHint: string | null;
    versionWarning: string | null;
    issue: string | null;
    version: string | null;
  };
}

export interface PetSheet {
  width: number;
  height: number;
  columns: number;
  rows: number;
  cellWidth: number;
  cellHeight: number;
  animations: Record<string, { row: number; frames: number }>;
}

export interface PetPack {
  id: string;
  name: string;
  description?: string;
  source: "builtin" | "pack";
  path?: string;
  sheet?: PetSheet;
}

export interface PetImage {
  dataUrl: string;
  sheet: PetSheet;
}

export interface DemoRequest {
  kind:
    | "session"
    | "prompt"
    | "progress"
    | "question"
    | "permission"
    | "complete"
    | "fail"
    | "idle"
    | "reset";
}

export interface BoardHandoff {
  id: string;
  host: HostId;
  sessionId: string;
  createdAt: number;
  structured: boolean;
  questionId: string;
  selections: { id: string; selected: string[] }[];
}
