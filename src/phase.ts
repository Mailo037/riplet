import type { Snapshot } from './ipc';

export type Mode = 'waiting' | 'idle' | 'recording' | 'processing' | 'error';

const working: Record<string, string> = {
  starting: 'Starting',
  finalizing_asr: 'Writing it down',
  refining: 'Cleaning up',
  inserting: 'Typing it in',
};

export function phaseDetails(snapshot: Snapshot | null): { mode: Mode; label: string } {
  if (!snapshot) return { mode: 'waiting', label: 'Connecting' };
  if (snapshot.phase === 'error' || snapshot.error) return { mode: 'error', label: 'That did not work' };
  if (snapshot.phase === 'recording') return { mode: 'recording', label: snapshot.paused ? 'Paused' : 'Listening' };
  if (snapshot.phase === 'finalizing_asr' && (snapshot.mode === 'import' || snapshot.mode === 'retry')) {
    return { mode: 'processing', label: 'Transcribing audio' };
  }
  if (snapshot.phase === 'refining' && snapshot.mode === 'translate') return { mode: 'processing', label: 'Translating' };
  if (snapshot.phase === 'refining' && snapshot.mode === 'edit') return { mode: 'processing', label: 'Editing' };
  if (working[snapshot.phase]) return { mode: 'processing', label: working[snapshot.phase] };
  if (snapshot.phase === 'completed') return { mode: 'idle', label: 'Done' };
  return { mode: 'idle', label: 'Ready' };
}
