/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest';
import { messages, turkish } from './messages';

// The sources whose errors can reach the interface.
const sources = import.meta.glob<string>(
  [
    '../crates/protocol/src/lib.rs',
    '../crates/dns/src/lib.rs',
    '../crates/engine/src/divert.rs',
    '../crates/engine/src/windivert.rs',
    '../crates/service/src/controller.rs',
    '../crates/service/src/service.rs',
    '../crates/service/src/tuner.rs',
    '../src-tauri/src/lib.rs',
  ],
  { query: '?raw', import: 'default', eager: true },
);

/** The sentences in the code before the unit tests, with each varying part as `{}`. */
function sentences(source: string): string[] {
  const code = source.split(/#\[cfg\(test\)\]\s+mod tests/)[0].replace(/^\s*\/\/.*$/gm, '');
  return [...code.matchAll(/"((?:[A-Z]|\{[a-z]*\})[^"\\]* [^"\\]*\.)"/g)].map(([, text]) =>
    text.replace(/\{[a-z]*\}/g, '{}'),
  );
}

describe('Turkish messages', () => {
  it('are checked against all eight sources', () => {
    expect(Object.keys(sources)).toHaveLength(8);
  });

  it.each(Object.entries(sources))('cover every sentence of %s', (_, source) => {
    const found = sentences(source);
    expect(found.length).toBeGreaterThan(0);
    expect(found.filter((text) => !Object.hasOwn(messages, text))).toEqual([]);
  });

  it('keep the varying parts and translate a message inside a message', () => {
    expect(turkish('WinDivert.dll could not be read.')).toBe('WinDivert.dll okunamadı.');
    expect(
      turkish('DNS protection could not start: The WinDivert filter is invalid (position 12).'),
    ).toBe('DNS koruması başlatılamadı: WinDivert filtresi geçersiz (konum 12).');
  });

  it('show an unknown message as it came', () => {
    expect(turkish('Something new.')).toBe('Something new.');
    expect(turkish('constructor')).toBe('constructor');
  });
});
