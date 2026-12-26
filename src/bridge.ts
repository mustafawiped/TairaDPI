import { invoke, isTauri } from '@tauri-apps/api/core';

export type Phase = 'stopped' | 'running' | 'faulted';
export type SplitAt = 'record1' | 'record2' | 'sni';
export type SplitOrder = 'normal' | 'reverse';
export type FakeMode =
  'off' | 'wrong_sequence' | 'ttl' | 'wrong_checksum' | 'sequence_and_checksum';
export type Profile = {
  splitAt: SplitAt;
  order: SplitOrder;
  fakeMode: FakeMode;
  fakeTtl: number;
  tcpReassembly: boolean;
};
export type Method = 'auto' | 'manual';
export type DnsProvider = 'off' | 'cloudflare' | 'quad9' | 'google';
export type DnsState = 'off' | 'protected' | 'fallback' | 'unprotected' | 'faulted';
export type DnsStatus = { state: DnsState; answered: number; fallback: number; passed: number };
export type Settings = { autoConnect: boolean; method: Method; manual: Profile; dns: DnsProvider };
export type TuningResult =
  'selected' | 'slow' | 'not_blocked' | 'not_found' | 'unreachable' | 'failed';
export type Tuning = {
  state: 'needed' | 'running' | 'ready';
  // The candidate being tried, from 1; 0 while the network itself is measured.
  step: number;
  steps: number;
  result: TuningResult | null;
};
export type Snapshot = {
  phase: Phase;
  uptimeSeconds: number;
  captured: number;
  split: number;
  firstSegment: number;
  reassembled: number;
  fakeSent: number;
  errors: number;
  pendingFlows: number;
  bufferedBytes: number;
  settings: Settings;
  profile: Profile;
  dns: DnsStatus;
  tuning: Tuning;
  driverReady: boolean;
  message: string | null;
};

export const desktop = isTauri();
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!desktop) return Promise.reject(new Error('This works only in the TairaDPI desktop app.'));
  return invoke<T>(command, args);
}

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
