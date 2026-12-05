import type { DnsProvider, Profile, Snapshot } from './bridge';

const splitLabels = {
  record1: 'TLS başlığı · 1 bayt',
  record2: 'TLS başlığı · 2 bayt',
  sni: 'SNI ortası',
} as const;

export function profileLabel(profile: Profile): string {
  const parts: string[] = [splitLabels[profile.splitAt]];
  if (profile.order === 'reverse') parts.push('ters sıra');
  if (profile.tcpReassembly) parts.push('birleştirme');
  switch (profile.fakeMode) {
    case 'wrong_sequence':
      parts.push('sahte: SEQ');
      break;
    case 'ttl':
      parts.push(`sahte: TTL ${profile.fakeTtl}`);
      break;
    case 'wrong_checksum':
      parts.push('sahte: checksum');
      break;
    case 'sequence_and_checksum':
      parts.push('sahte: SEQ+checksum');
      break;
  }
  return parts.join(' · ');
}

export function providerName(provider: DnsProvider): string {
  switch (provider) {
    case 'cloudflare':
      return 'Cloudflare';
    case 'quad9':
      return 'Quad9';
    case 'google':
      return 'Google';
    case 'off':
      return 'Kapalı';
  }
}

export function dnsLine(snapshot: Snapshot): string | null {
  if (snapshot.phase !== 'running' || snapshot.settings.dns === 'off') return null;
  const provider = providerName(snapshot.settings.dns);
  switch (snapshot.dns.state) {
    case 'faulted':
      return 'DNS koruması başlatılamadı.';
    case 'unprotected':
      return `DNS korumasız: ${provider} yanıt vermiyor, ağınızın DNS’i kullanılıyor.`;
    case 'fallback':
      return `DNS yedek yolda: ${provider} şifresiz UDP ile soruluyor.`;
    default: {
      const line = `DNS koruması açık (${provider}).`;
      return snapshot.uptimeSeconds < 300 ? `${line} Discord açıksa kapatıp yeniden açın.` : line;
    }
  }
}
