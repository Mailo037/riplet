import { t, type Text } from './i18n';
import type { Snapshot } from './ipc';

export type Mode = 'waiting' | 'idle' | 'recording' | 'processing' | 'error';

const working: Record<string, Text> = {
  starting: 'Starting',
  finalizing_asr: 'Writing it down',
  refining: 'Cleaning up',
  inserting: 'Typing it in',
};

function phaseStep(snapshot: Snapshot | null): { mode: Mode; step: Text } {
  if (!snapshot) return { mode: 'waiting', step: 'Connecting' };
  // A finished dictation can carry a hint, for example that the microphone was lost on the way.
  const carriesOn = snapshot.phase in working || snapshot.phase === 'recording' || snapshot.phase === 'completed';
  if (snapshot.phase === 'error' || (snapshot.error && !carriesOn)) return { mode: 'error', step: 'That did not work' };
  if (snapshot.phase === 'recording' && snapshot.prompt && !snapshot.paused) return { mode: 'recording', step: 'Listening for a prompt' };
  if (snapshot.phase === 'recording') return { mode: 'recording', step: snapshot.paused ? 'Paused' : 'Listening' };
  if (snapshot.phase === 'finalizing_asr' && (snapshot.mode === 'import' || snapshot.mode === 'retry')) {
    return { mode: 'processing', step: 'Transcribing audio' };
  }
  if (snapshot.phase === 'refining' && snapshot.mode === 'translate') return { mode: 'processing', step: 'Translating' };
  if (snapshot.phase === 'refining' && snapshot.prompt) return { mode: 'processing', step: 'Writing the prompt' };
  if (snapshot.phase === 'refining' && snapshot.mode === 'edit') return { mode: 'processing', step: 'Editing' };
  if (working[snapshot.phase]) return { mode: 'processing', step: working[snapshot.phase] };
  if (snapshot.phase === 'completed') return { mode: 'idle', step: 'Done' };
  return { mode: 'idle', step: 'Ready' };
}

export function phaseDetails(snapshot: Snapshot | null) {
  const phase = phaseStep(snapshot);
  return { ...phase, label: t(phase.step) };
}
