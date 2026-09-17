type Kind =
  | 'overview'
  | 'settings'
  | 'activity'
  | 'shield'
  | 'arrow'
  | 'power'
  | 'check'
  | 'info'
  | 'close'
  | 'refresh'
  | 'code'
  | 'device'
  | 'external'
  | 'layers';
// Small local SVGs keep the interface independent of icon/font CDNs.
const paths: Record<Kind, string> = {
  layers: 'M12 3 2 8l10 5L22 8z M2 12l10 5 10-5 M2 16l10 5 10-5',
  overview: 'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
  settings: 'M4 7h16 M4 17h16 M8 4v6 M16 14v6',
  activity: 'M3 12h4l3-8 4 16 3-8h4',
  shield: 'M12 3l8 3v6c0 5-8 9-8 9s-8-4-8-9V6z M8 12l3 3 5-6',
  arrow: 'M5 12h14 M13 6l6 6-6 6',
  power: 'M12 3v9 M6.3 5.8a9 9 0 1 0 11.4 0',
  check: 'M5 12l4 4L19 6',
  info: 'M12 10v7 M12 7h.01 M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0',
  close: 'M6 6l12 12 M6 18L18 6',
  refresh: 'M20 7v5h-5 M4 17v-5h5 M5.5 7a8 8 0 0 1 13-1L20 8 M4 16l1.5 2a8 8 0 0 0 13-1',
  code: 'M8 6l-6 6 6 6 M16 6l6 6-6 6 M14 3l-4 18',
  device: 'M4 3h16v14H4z M8 21h8 M12 17v4',
  external: 'M14 3h7v7 M21 3L10 14 M10 3H3v18h18v-7',
};
export function Icon({ name, size = 20 }: { name: Kind; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={paths[name]} />
    </svg>
  );
}
export function Mark({ className = '' }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 64 64" fill="none" aria-hidden="true">
      <rect width="64" height="64" rx="16" fill="currentColor" />
      <path d="M15 19h34v8H36v24h-8V27H15z" fill="#f7f8f2" />
      <path d="M43 35h6v16h-6z" fill="#b6d1a9" />
    </svg>
  );
}
