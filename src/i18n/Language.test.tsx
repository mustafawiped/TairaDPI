import { act, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initialLanguage, LanguageProvider, useLanguage } from './Language';

const { call } = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../bridge', () => ({ desktop: true, call }));

function Probe() {
  const { text, unsaved, choose } = useLanguage();
  return (
    <>
      <p>{text.settings.title}</p>
      {unsaved && <p>unsaved</p>}
      <button onClick={() => choose('tr')}>tr</button>
    </>
  );
}

beforeEach(() => {
  call.mockReset();
  vi.stubGlobal('navigator', { ...navigator, language: 'en-US' });
});

describe('language', () => {
  it('starts with the stored choice', async () => {
    call.mockResolvedValue('tr');
    expect(await initialLanguage()).toBe('tr');
    expect(call).toHaveBeenCalledWith('get_language');
  });

  it('falls back to the web view, and to English for any third language', async () => {
    call.mockRejectedValue(new Error('no'));
    expect(await initialLanguage()).toBe('en');
    vi.stubGlobal('navigator', { language: 'tr-TR' });
    expect(await initialLanguage()).toBe('tr');
    vi.stubGlobal('navigator', { language: 'de-DE' });
    expect(await initialLanguage()).toBe('en');
  });

  it('switches at once and stores the choice', async () => {
    call.mockResolvedValue(null);
    render(
      <LanguageProvider initial="en">
        <Probe />
      </LanguageProvider>,
    );
    expect(document.documentElement.lang).toBe('en');
    await act(async () => fireEvent.click(screen.getByRole('button')));
    expect(screen.getByText('Ayarlar')).toBeTruthy();
    expect(document.documentElement.lang).toBe('tr');
    expect(call).toHaveBeenCalledWith('set_language', { language: 'tr' });
    expect(screen.queryByText('unsaved')).toBeNull();
  });

  it('still switches when the choice cannot be stored, and says so', async () => {
    call.mockRejectedValue(new Error('no'));
    render(
      <LanguageProvider initial="en">
        <Probe />
      </LanguageProvider>,
    );
    await act(async () => fireEvent.click(screen.getByRole('button')));
    expect(screen.getByText('Ayarlar')).toBeTruthy();
    expect(screen.getByText('unsaved')).toBeTruthy();
  });
});
