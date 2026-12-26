import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import { call, desktop } from '../bridge';
import { en, type Text } from './en';
import { tr } from './tr';

export type Language = 'en' | 'tr';
const texts: Record<Language, Text> = { en, tr };

type Value = {
  language: Language;
  text: Text;
  // Whether the last choice could not be stored.
  unsaved: boolean;
  choose: (language: Language) => void;
};

const LanguageContext = createContext<Value>({
  language: 'en',
  text: en,
  unsaved: false,
  choose: () => {},
});

/** The stored choice, or else the language of Windows. */
export async function initialLanguage(): Promise<Language> {
  if (desktop) {
    try {
      return (await call<string>('get_language')) === 'tr' ? 'tr' : 'en';
    } catch {
      // The interface still opens, in the language of the web view.
    }
  }
  return navigator.language.toLowerCase().startsWith('tr') ? 'tr' : 'en';
}

export function LanguageProvider({
  initial,
  children,
}: {
  initial: Language;
  children: ReactNode;
}) {
  const [language, setLanguage] = useState(initial);
  const [unsaved, setUnsaved] = useState(false);
  // Before paint is not needed: only assistive technology and hyphenation read it.
  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);
  const choose = useCallback((next: Language) => {
    setLanguage(next);
    setUnsaved(false);
    // The application also renames its tray menu.
    if (desktop) void call('set_language', { language: next }).catch(() => setUnsaved(true));
  }, []);
  const value = useMemo(
    () => ({ language, text: texts[language], unsaved, choose }),
    [language, unsaved, choose],
  );
  return <LanguageContext value={value}>{children}</LanguageContext>;
}

export const useLanguage = () => useContext(LanguageContext);
export const useText = () => useContext(LanguageContext).text;
