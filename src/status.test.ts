import { describe, expect, it } from 'vitest';
import { providerName } from './status';

describe('status text', () => {
  it('names providers', () => {
    expect(providerName('cloudflare')).toBe('Cloudflare');
    expect(providerName('quad9')).toBe('Quad9');
    expect(providerName('google')).toBe('Google');
    expect(providerName('off')).toBe('Kapalı');
  });
});
