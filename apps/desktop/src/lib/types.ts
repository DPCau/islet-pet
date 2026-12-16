export type HostId =
  | "claude_code"
  | "codex"
  | "workbuddy"
  | "workbuddy_cli"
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
  mood: PetMood;
  animation: string;
  bubble?: string;
  host?: HostId;
}

export interface ActivityItem {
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
}

export interface RuntimeInfo {
  port: number;
  token: string;
  dataDir: string;
  version: string;
  ingressUrl: string;
}

export interface Settings {
  islandEnabled: boolean;
  petEnabled: boolean;
  petId: string;
  petScale: number;
  reducedMotion: boolean;
  soundEnabled: boolean;
  islandTopOffset: number;
  petX: number | null;
  petY: number | null;
  ingressPort: number;
}

export type SettingsPatch = Partial<Omit<Settings, "petX" | "petY">>;

export interface SettingsView extends Settings {
  revision: number;
}

export interface HostCapabilities {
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
  source: "builtin" | "codex";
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
