import { useEffect, useMemo, useRef, useState } from 'react';
import { getSayings, t, type Text } from './i18n';

export const LOADING_HINT = 'Getting ready. Keep talking.';
export const AFTER_HINT = 'Text appears when you stop.';

const CHANGE_MS = 4000;

// A random saying for a step, never the same twice in a row. Long steps get a new one now and then.
// Each language has its own sayings next to its texts, in src/i18n.
export function useSaying(step: Text | '', changing: boolean) {
  const [turn, setTurn] = useState(0);
  const last = useRef('');
  const sayings = getSayings();
  const known = step in sayings;
  useEffect(() => {
    if (!known || !changing) return;
    const timer = window.setInterval(() => setTurn((old) => old + 1), CHANGE_MS);
    return () => window.clearInterval(timer);
  }, [step, known, changing]);
  return useMemo(() => {
    if (!step) return '';
    const options = [t(step), ...(sayings as Record<string, string[]>)[step] ?? []].filter((saying) => !known || saying !== last.current);
    last.current = options[Math.floor(Math.random() * options.length)];
    return last.current;
    // `turn` asks for a new saying.
  }, [step, known, sayings, turn]);
}
