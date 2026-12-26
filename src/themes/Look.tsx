import type { ReactNode } from 'react';
import { InternationalizationProvider } from '@astryxdesign/core/i18n';
import trTR from '@astryxdesign/core/locales/tr-TR.generated.js';
import { Theme } from '@astryxdesign/core/theme';
import { useText } from '../i18n/Language';
import { tairaTheme } from './taira.js';

// English is built into the components.
const messages = { 'tr-TR': trTR };

/** The theme and the words of the interface components, in the chosen language. */
export function Look({ children }: { children: ReactNode }) {
  const { locale } = useText();
  return (
    <InternationalizationProvider locale={locale} messages={messages}>
      <Theme theme={tairaTheme} mode="dark">
        {children}
      </Theme>
    </InternationalizationProvider>
  );
}
