import { defineTheme } from '@astryxdesign/core/theme';

export const colorModes = ['dark'];

/**
 * Black, white and the logo's violet; amber only for what needs attention. After a change here,
 * run `npm run theme`: the app loads the built files, so no style is made at run time and the
 * content security policy can stay strict.
 */
export const taira = defineTheme({
  name: 'taira',
  typography: {
    scale: { base: 14, ratio: 1.2 },
    body: { family: 'Inter', fallbacks: "'Segoe UI', sans-serif" },
    heading: { family: 'Inter', fallbacks: "'Segoe UI', sans-serif" },
  },
  radius: { base: 4, multiplier: 1.25 },
  motion: { fast: 180, medium: 360, ratio: 0.75 },
  tokens: {
    '--color-accent': '#8052ff',
    '--color-on-accent': '#ffffff',
    '--color-accent-muted': '#22163f',
    '--color-text-accent': '#a789ff',
    '--color-icon-accent': '#a789ff',
    '--color-background-body': '#000000',
    '--color-neutral': '#1c1926',
    '--color-background-surface': '#000000',
    '--color-background-card': '#0d0b14',
    '--color-background-popover': '#0d0b14',
    '--color-background-muted': '#15131c',
    '--color-text-primary': '#ffffff',
    '--color-text-secondary': '#a09ca9',
    '--color-text-disabled': '#a09ca9',
    '--color-icon-primary': '#ffffff',
    '--color-icon-secondary': '#a09ca9',
    '--color-border': '#211e2a',
    '--color-border-emphasized': '#3a3547',
    '--color-border-control': '#77718a',
    '--color-track': '#2a2636',
    '--color-text-warning': '#ffd27a',
    '--color-warning': '#ffb829',
    '--color-warning-muted': '#1f1605',
    '--focus-outline-color': '#a789ff',
  },
  components: {
    // The track's edge and the thumb keep 3:1 against black, on and off.
    switch: {
      base: { boxShadow: 'inset 0 0 0 1px var(--color-border-control)' },
      checked: { boxShadow: 'none' },
    },
    'switch-thumb': {
      base: { backgroundColor: 'var(--color-text-secondary)' },
      checked: { backgroundColor: 'var(--color-on-accent)' },
    },
    'switch-label': { base: { fontWeight: '450' } },
    'collapsible-trigger': {
      base: {
        minHeight: '48px',
        fontSize: '15px',
        fontWeight: '620',
        letterSpacing: '-0.01em',
      },
    },
    // Locked choices stay readable.
    'segmented-control': { base: { opacity: '1' } },
    'segmented-control-item': {
      disabled: { opacity: '1', color: 'var(--color-text-secondary)' },
      selected: { backgroundColor: 'var(--color-accent)', color: 'var(--color-on-accent)' },
    },
  },
});
