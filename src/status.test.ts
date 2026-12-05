import { describe, expect, it } from 'vitest';
import type { DnsStatus, Profile, Settings, Snapshot } from './bridge';
import { dnsLine, profileLabel, providerName } from './status';

const profile: Profile = {
  splitAt: 'record2',
  order: 'normal',
  fakeMode: 'off',
  fakeTtl: 3,
  tcpReassembly: false,
};
const settings: Settings = {
  autoConnect: false,
  method: 'auto',
  manual: profile,
  dns: 'cloudflare',
};
const dns: DnsStatus = { state: 'protected', answered: 0, fallback: 0, passed: 0 };
const snap = (over: Partial<Snapshot> = {}): Snapshot => ({
  phase: 'running',
  uptimeSeconds: 60,
  captured: 0,
  split: 0,
  firstSegment: 0,
  reassembled: 0,
  fakeSent: 0,
  errors: 0,
  pendingFlows: 0,
  bufferedBytes: 0,
  settings,
  profile,
  dns,
  driverReady: true,
  message: null,
  ...over,
});

describe('status text', () => {
  it('labels profiles', () => {
    expect(profileLabel(profile)).toBe('TLS başlığı · 2 bayt');
    expect(
      profileLabel({
        ...profile,
        order: 'reverse',
        tcpReassembly: true,
        fakeMode: 'ttl',
        fakeTtl: 32,
      }),
    ).toBe('TLS başlığı · 2 bayt · ters sıra · birleştirme · sahte: TTL 32');
    expect(profileLabel({ ...profile, splitAt: 'sni', fakeMode: 'sequence_and_checksum' })).toBe(
      'SNI ortası · sahte: SEQ+checksum',
    );
    expect(profileLabel({ ...profile, splitAt: 'record1', fakeMode: 'wrong_sequence' })).toBe(
      'TLS başlığı · 1 bayt · sahte: SEQ',
    );
    expect(profileLabel({ ...profile, fakeMode: 'wrong_checksum' })).toBe(
      'TLS başlığı · 2 bayt · sahte: checksum',
    );
  });

  it('names providers', () => {
    expect(providerName('cloudflare')).toBe('Cloudflare');
    expect(providerName('quad9')).toBe('Quad9');
    expect(providerName('google')).toBe('Google');
    expect(providerName('off')).toBe('Kapalı');
  });

  it('describes DNS state', () => {
    expect(dnsLine(snap({ phase: 'stopped' }))).toBeNull();
    expect(dnsLine(snap({ settings: { ...settings, dns: 'off' } }))).toBeNull();
    expect(dnsLine(snap())).toBe(
      'DNS koruması açık (Cloudflare). Discord açıksa kapatıp yeniden açın.',
    );
    expect(dnsLine(snap({ uptimeSeconds: 400 }))).toBe('DNS koruması açık (Cloudflare).');
    expect(
      dnsLine(
        snap({ settings: { ...settings, dns: 'quad9' }, dns: { ...dns, state: 'fallback' } }),
      ),
    ).toBe('DNS yedek yolda: Quad9 şifresiz UDP ile soruluyor.');
    expect(dnsLine(snap({ dns: { ...dns, state: 'unprotected' } }))).toBe(
      'DNS korumasız: Cloudflare yanıt vermiyor, ağınızın DNS’i kullanılıyor.',
    );
    expect(dnsLine(snap({ dns: { ...dns, state: 'faulted' } }))).toBe(
      'DNS koruması başlatılamadı.',
    );
  });
});
