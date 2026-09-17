import { invoke, isTauri } from '@tauri-apps/api/core';

export type Strategy = 'sni_split' | 'tls_record_split' | 'reverse_tls_split' | 'reverse_sni_split';
export type FakeMode =
  'off' | 'wrong_sequence' | 'ttl' | 'wrong_checksum' | 'sequence_and_checksum';
export type Settings = {
  autoConnect: boolean;
  strategy: Strategy;
  tcpReassembly: boolean;
  fakeMode: FakeMode;
  fakeTtl: number;
};
export type Snapshot = {
  phase: 'stopped' | 'running' | 'faulted';
  captured: number;
  split: number;
  errors: number;
  fakeSent: number;
  reassembled: number;
  reassemblyBypassed: number;
  pendingFlows: number;
  bufferedBytes: number;
  uptimeSeconds: number;
  settings: Settings;
  driverReady: boolean;
  message: string | null;
};

export const desktop = isTauri();
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!desktop)
    return Promise.reject(new Error('Bu işlem TairaDPI masaüstü uygulamasında kullanılabilir.'));
  return invoke<T>(command, args);
}

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function duration(seconds: number): string {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return `${String(hours).padStart(2, '0')}:${String(minutes).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
}
