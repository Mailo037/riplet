// On Android the page also runs inside the keyboard, where there is no Tauri. This answers the same
// calls and events there, so every part of the interface works in both places. The other side is
// `Keyboard.kt`. It must be the first import, because `ipc.ts` looks for Tauri when it loads.
type Host = {
  invoke: (id: number, command: string) => void;
  press: (key: KeyboardKey) => void;
  field: () => string;
};
export type KeyboardKey = 'space' | 'delete' | 'enter' | 'keyboards' | 'riplet';
export type KeyboardField = { password: boolean };

declare global {
  interface Window {
    RipletKeyboard?: Host;
    ripletKeyboard?: { answer: (id: number, result: { value: unknown } | { error: string }) => void; event: (name: string, payload: unknown) => void };
  }
}

const host = window.RipletKeyboard;
type Listener = (payload: unknown) => void;
const listeners = new Map<number, { name: string; call: Listener }>();
const waiting = new Map<number, { done: Listener; failed: Listener }>();
let next = 1;

if (host) {
  const callbacks = new Map<number, Listener>();
  window.ripletKeyboard = {
    answer(id, result) {
      const call = waiting.get(id);
      waiting.delete(id);
      if ('error' in result) call?.failed(result.error);
      else call?.done(result.value);
    },
    event(name, payload) {
      listeners.forEach((listener) => { if (listener.name === name) listener.call(payload); });
    },
  };
  Object.assign(window, {
    isTauri: true,
    __TAURI_INTERNALS__: {
      metadata: { currentWindow: { label: 'keyboard' }, currentWebview: { windowLabel: 'keyboard', label: 'keyboard' } },
      transformCallback(callback: Listener) {
        callbacks.set(next, callback);
        return next++;
      },
      unregisterCallback: (id: number) => callbacks.delete(id),
      invoke(command: string, args: { event?: string; handler?: number; eventId?: number } = {}) {
        if (command === 'plugin:event|listen') {
          const { event = '', handler = 0 } = args;
          listeners.set(handler, { name: event, call: (payload) => callbacks.get(handler)?.({ event, id: handler, payload }) });
          return Promise.resolve(handler);
        }
        if (command === 'plugin:event|unlisten') {
          listeners.delete(args.eventId ?? 0);
          return Promise.resolve();
        }
        return new Promise((done, failed) => {
          waiting.set(next, { done, failed });
          host.invoke(next++, command);
        });
      },
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: (_: string, id: number) => listeners.delete(id) },
  });
}

// The keyboard itself: its keys, and the text field above it.
export const keyboard = {
  press: (key: KeyboardKey) => host?.press(key),
  field: (): KeyboardField => (host ? JSON.parse(host.field()) as KeyboardField : { password: false }),
  onField(callback: (field: KeyboardField) => void) {
    const id = next++;
    listeners.set(id, { name: 'keyboard-field', call: (payload) => callback(payload as KeyboardField) });
    return () => { listeners.delete(id); };
  },
};
