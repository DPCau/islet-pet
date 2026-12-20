type Props = { className?: string };

const base = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.7,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  viewBox: "0 0 24 24",
  "aria-hidden": true,
};

export function ChevronDown({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="m6 9 6 6 6-6" />
    </svg>
  );
}

export function ChevronUp({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="m18 15-6-6-6 6" />
    </svg>
  );
}

export function SettingsIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.7 1.7 0 0 0 .34 1.88l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.88-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.11-1.55 1.7 1.7 0 0 0-1.88.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.64 8.9a1.7 1.7 0 0 0-.34-1.88l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.88-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9c.14.4.42.74.8.96.34.2.73.3 1.12.3H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1Z" />
    </svg>
  );
}

export function CloseIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M18 6 6 18M6 6l12 12" />
    </svg>
  );
}

export function SparkleIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="m12 3 1.6 4.6L18 9.2l-4.4 1.6L12 15.4l-1.6-4.6L6 9.2l4.4-1.6L12 3Z" />
      <path d="m19 15 .8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8L19 15Z" />
    </svg>
  );
}

export function CopyIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M5 15V6a2 2 0 0 1 2-2h9" />
    </svg>
  );
}

export function RefreshIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M20 11a8 8 0 1 0-.6 4" />
      <path d="M20 4v7h-7" />
    </svg>
  );
}

export function ChatIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M21 12a8 8 0 0 1-8 8H7l-4 2 1.4-4.2A8 8 0 1 1 21 12Z" />
    </svg>
  );
}

export function ShieldIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M12 3 5 6v5c0 4.4 2.9 8.4 7 9.5 4.1-1.1 7-5.1 7-9.5V6l-7-3Z" />
      <path d="m9 12 2 2 4-4" />
    </svg>
  );
}

export function FolderIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z" />
    </svg>
  );
}

export function InfoIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v5M12 8h.01" />
    </svg>
  );
}

export function SlidersIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h9M17 18h3" />
      <circle cx="15" cy="6" r="2" />
      <circle cx="9" cy="12" r="2" />
      <circle cx="15" cy="18" r="2" />
    </svg>
  );
}

export function TerminalIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="m7 9 3 3-3 3M13 15h4" />
    </svg>
  );
}

export function IslandIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <rect x="2.5" y="7" width="19" height="10" rx="5" />
      <path d="M6 12h3" />
      <circle cx="17" cy="12" r="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function PawIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <ellipse cx="6.5" cy="10" rx="2" ry="2.6" />
      <ellipse cx="17.5" cy="10" rx="2" ry="2.6" />
      <ellipse cx="9.5" cy="5.6" rx="1.8" ry="2.4" />
      <ellipse cx="14.5" cy="5.6" rx="1.8" ry="2.4" />
      <path d="M12 12c-2.8 0-5 2.1-5 4.4 0 1.7 1.4 2.6 3.2 2.2.7-.2 1.2-.2 1.8-.2s1.1 0 1.8.2c1.8.4 3.2-.5 3.2-2.2 0-2.3-2.2-4.4-5-4.4Z" />
    </svg>
  );
}

export function PlayIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M8 5v14l11-7L8 5Z" />
    </svg>
  );
}

export function AlertIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M12 4 3 20h18L12 4Z" />
      <path d="M12 9v5M12 17h.01" />
    </svg>
  );
}

export function CheckIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="m5 12 5 5L20 7" />
    </svg>
  );
}

export function WrenchIcon({ className }: Props) {
  return (
    <svg {...base} className={className}>
      <path d="M14.7 6.3a4 4 0 0 0-5.4 5.4L3 18l3 3 6.3-6.3a4 4 0 0 0 5.4-5.4l-2.5 2.5-2.8-.7-.7-2.8 2.5-2.5Z" />
    </svg>
  );
}

export function ExternalIcon() {
  return (
    <svg {...base}>
      <path d="M14 4h6v6M20 4l-9 9M10 5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-4" />
    </svg>
  );
}

export function BluetoothIcon() {
  return (
    <svg {...base}>
      <path d="M5.5 6 18 17l-6 5V2l6 5L5.5 18" />
    </svg>
  );
}

export function IsletMark() {
  return (
    <svg className="brand-mark" viewBox="0 0 48 48" aria-hidden="true">
      <rect width="48" height="48" rx="13" fill="#202737" />
      <rect x="7" y="29" width="34" height="8" rx="4" fill="#779cff" />
      <g fill="#f6f9ff" stroke="#202737" strokeWidth="1.8">
        <path d="M12 21c0-2 .6-4 1.8-5.7C11 10 17.9 6.5 21 11a14 14 0 016 0c3.1-4.5 10-1 7.2 4.3A11 11 0 0136 21c0 7-5 12-12 12s-12-5-12-12Z" />
      </g>
      <g fill="#202737"><ellipse cx="19.5" cy="21" rx="1.6" ry="2.3" /><ellipse cx="28.5" cy="21" rx="1.6" ry="2.3" /></g>
      <path d="M22 25q2 2.5 4 0" stroke="#202737" strokeLinecap="round" strokeWidth="1.5" fill="none" />
    </svg>
  );
}
