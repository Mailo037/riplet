import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useDictation } from './hooks';
import { t, translate } from './i18n';
import { errorMessage, api, type Snapshot } from './ipc';
import { keyboard, type KeyboardKey } from './keyboardBridge';
import { lastWords, VoiceWave } from './Overlay';
import { phaseDetails } from './phase';
import { AFTER_HINT, LOADING_HINT, useSaying } from './sayings';
import { Icon, type IconName } from './ui/Icon';
import './keyboard.css';

const REPEAT_AFTER = 400;
const REPEAT_EVERY = 60;

// Acts on touch, not on release, like every keyboard. Delete repeats while it is held.
function Key({ name, label, icon, repeat = false, children }: { name: KeyboardKey; label: string; icon?: IconName; repeat?: boolean; children?: ReactNode }) {
  const timer = useRef(0);
  const stop = () => window.clearTimeout(timer.current);
  useEffect(() => stop, []);
  const press = (delay = REPEAT_AFTER) => {
    keyboard.press(name);
    if (repeat) timer.current = window.setTimeout(() => press(REPEAT_EVERY), delay);
  };
  return <button type="button" className={`keyboard-key key-${name}`} aria-label={label}
    onPointerDown={(event) => { event.currentTarget.setPointerCapture(event.pointerId); press(); }} onPointerUp={stop} onPointerCancel={stop}
    onClick={(event) => { if (event.detail === 0) keyboard.press(name); }}>
    {icon ? <Icon name={icon} size={22} /> : children}
  </button>;
}

// The pill of the desktop app, as big as a keyboard. It shows the same dictation in the same words.
export function Keyboard() {
  const { snapshot, error, busy, cancel } = useDictation();
  const [failed, setFailed] = useState<string | null>(null);
  const [hidden, setHidden] = useState<Snapshot | null>(null);
  const [field, setField] = useState(keyboard.field);
  useEffect(() => keyboard.onField(setField), []);
  const { mode, step } = phaseDetails(snapshot);
  const recording = mode === 'recording';
  const working = mode === 'processing';
  const active = recording || working;
  const problem = failed || error || (snapshot?.error && translate(snapshot.error)) || null;
  const shown = !active && !!problem && (!!failed || snapshot !== hidden);
  // Another text field is a new start.
  useEffect(() => { setFailed(null); setHidden(snapshot); }, [field]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (active) setFailed(null); }, [active]);

  const spoken = active ? snapshot?.final_text || snapshot?.raw_transcript || '' : '';
  const hint = useSaying(!recording || spoken ? '' : snapshot?.words === 'after' ? AFTER_HINT : snapshot?.words === 'loading' ? LOADING_HINT : '', false);
  const note = useSaying(working ? step : '', true);
  async function toggle() {
    setFailed(null);
    try { await api.toggleDictationHere(); }
    catch (cause) { setFailed(errorMessage(cause)); }
  }
  const quiet = field.password ? t('Riplet does not listen in password fields.') : recording ? hint || t('Tap again when done') : note || t('Tap and speak');
  const locked = field.password || busy || working || mode === 'waiting';

  return <main className={`keyboard ${recording ? 'recording' : ''} ${working ? 'working' : ''} ${shown ? 'failed' : ''}`}>
    <div className="keyboard-text" role="status">
      {shown ? <p>{problem}</p>
        : spoken ? <p className="live-words">{lastWords(spoken).map(({ word, id }) => <span key={id}>{word} </span>)}{recording && <i className="caret" />}</p>
        : <p key={quiet} className="keyboard-hint fade">{quiet}</p>}
    </div>
    <button type="button" className="keyboard-app" aria-label={active ? t('Cancel') : t('Open Riplet')} onClick={() => { if (active) void cancel(); else keyboard.press('riplet'); }}>
      <Icon name={active ? 'close' : 'sliders'} size={20} />
    </button>
    <div className="keyboard-wave"><VoiceWave live={recording} bars={41} upright={false} /></div>
    <div className="keyboard-row">
      <Key name="keyboards" label={t('Other keyboard')} icon="keyboard" />
      <Key name="space" label={t('Space')}><i /></Key>
      <button type="button" className="keyboard-mic" disabled={locked} aria-label={recording ? t('Stop dictation') : t('Start dictation')} onClick={() => void toggle()}>
        <Icon name={recording ? 'stop' : 'mic'} size={30} />
      </button>
      <Key name="delete" label={t('Delete')} icon="backspace" repeat />
      <Key name="enter" label={t('Enter')} icon="enter" />
    </div>
  </main>;
}
