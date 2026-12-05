type Kind = 'gear' | 'back';
// Small local SVGs keep the interface independent of icon/font CDNs.
const paths: Record<Kind, string> = {
  gear: 'M10.2 3h3.6l.5 2.3 1.6.9 2.2-.8 1.8 3.1-1.7 1.6v1.8l1.7 1.6-1.8 3.1-2.2-.8-1.6.9-.5 2.3h-3.6l-.5-2.3-1.6-.9-2.2.8-1.8-3.1 1.7-1.6v-1.8L4.1 8.5l1.8-3.1 2.2.8 1.6-.9z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
  back: 'M15 5l-7 7 7 7',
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
