import type { DnsProvider } from './bridge';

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
