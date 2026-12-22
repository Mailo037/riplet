import { useEffect, useRef, type ButtonHTMLAttributes, type ReactNode, type Ref } from 'react';
import { Icon, type IconName } from './Icon';
import { useLayers } from './layers';
import { useSoundLevels } from '../hooks';

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { icon?: IconName; kind?: 'main' | 'danger'; ref?: Ref<HTMLButtonElement> };

export function Button({ icon, kind, spin = false, className = '', children, ...rest }: ButtonProps & { spin?: boolean }) {
  return <button type="button" className={`button ${kind ?? ''} ${spin ? 'spin' : ''} ${className}`} {...rest}>{icon && <Icon name={icon} size={17} />}{children}</button>;
}

export function IconButton({ icon, label, size = 17, className = '', ...rest }: Omit<ButtonProps, 'children' | 'kind'> & { icon: IconName; label: string; size?: number }) {
  return <button type="button" className={`button icon-button ${className}`} aria-label={label} data-tooltip={label} {...rest}><Icon name={icon} size={size} /></button>;
}

// Slides its content open and shut. The last content stays while it closes.
export function Reveal({ open, children }: { open: boolean; children: ReactNode }) {
  const last = useRef<ReactNode>(null);
  if (open) last.current = children;
  return <div className={`reveal ${open ? 'open' : ''}`} inert={!open}><div>{last.current}</div></div>;
}

export function Notice({ message, danger = false, action }: { message: ReactNode; danger?: boolean; action?: ReactNode }) {
  return <Reveal open={!!message}><div className={`tile notice ${danger ? 'danger' : ''}`} role={danger ? 'alert' : 'status'}><span>{message}</span>{action}</div></Reveal>;
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return <div className="empty fade"><strong>{title}</strong>{children && <p>{children}</p>}</div>;
}

export function Setting({ title, detail, children, wide = false }: { title: ReactNode; detail?: ReactNode; children?: ReactNode; wide?: boolean }) {
  return <div className={`tile setting ${wide ? 'wide' : ''}`}><div className="setting-text"><span>{title}</span>{detail && <small>{detail}</small>}</div>{children}</div>;
}

interface SelectOption<T> { value: T; label: string; icon?: IconName; tooltip?: string; action?: ReactNode; disabled?: boolean }

export function Select<T extends string>({ label, value, options, onChange, disabled, placeholder }: {
  label: string; value: T; options: SelectOption<T>[]; onChange: (value: T) => void; disabled?: boolean; placeholder?: string;
}) {
  const current = options.find((option) => option.value === value);
  const selected = current?.label ?? placeholder ?? value;
  const { openMenu } = useLayers();
  return <button type="button" className="button select" aria-label={label} aria-description={selected} aria-haspopup="menu" disabled={disabled} onClick={(event) => {
    openMenu(options.map(({ value: next, ...option }) => ({
      ...option, checked: next === value, run: () => { if (next !== value) onChange(next); },
    })), event.currentTarget.getBoundingClientRect());
  }}>{current?.icon && <Icon name={current.icon} size={16} />}<span>{selected}</span><Icon name="chevron" size={16} /></button>;
}

export function Toggle({ label, on, onChange, disabled }: { label: string; on: boolean; onChange: (on: boolean) => void; disabled?: boolean }) {
  return <button type="button" className="toggle" role="switch" aria-label={label} aria-checked={on} disabled={disabled} onClick={() => onChange(!on)}><span /></button>;
}

export function Segments<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: { value: T; label: string }[]; onChange: (value: T) => void }) {
  return <div className="segments" role="group" aria-label={label}>{options.map((option) => <button key={option.value} type="button" aria-pressed={option.value === value} onClick={() => onChange(option.value)}>{option.label}</button>)}</div>;
}

// Scrolls, and fades the edge only where there is more to see.
export function Scroll({ children }: { children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const frame = ref.current;
    if (!frame?.firstElementChild) return;
    const update = () => {
      frame.style.setProperty('--above', `${Math.min(32, frame.scrollTop)}px`);
      frame.style.setProperty('--below', `${Math.min(32, Math.max(0, frame.scrollHeight - frame.clientHeight - frame.scrollTop))}px`);
    };
    const observer = new ResizeObserver(update);
    observer.observe(frame);
    observer.observe(frame.firstElementChild);
    frame.addEventListener('scroll', update, { passive: true });
    return () => { observer.disconnect(); frame.removeEventListener('scroll', update); };
  }, []);
  return <div className="scroll" ref={ref}><div>{children}</div></div>;
}

const bars = Array.from({ length: 26 }, (_, i) => 0.3 + 0.7 * Math.abs(Math.sin(i * 1.7) * Math.cos(i * 0.6)));

// Makes normal speech fill the bars; the microphone reports small numbers for it.
export function loudness(level: number) {
  return Number.isFinite(level) && level > 0.008 ? Math.min(1, 1.3 * Math.min(1, level) ** 0.6) : 0;
}

export function Wave({ count = 26, busy = false }: { count?: number; busy?: boolean }) {
  const [level] = useSoundLevels(!busy, 1);
  const size = loudness(level);
  return <span className={`wave ${busy ? 'busy' : ''}`} aria-hidden="true">{bars.slice(0, count).map((bar, i) => <i key={i} style={{ height: `${Math.round(12 + bar * Math.min(1, size + 0.12) * 88)}%`, animationDelay: `${i * -93}ms` }} />)}</span>;
}
