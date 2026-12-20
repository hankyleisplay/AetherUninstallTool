import { useEffect, useId, useRef, useState, type KeyboardEvent } from 'react';
import { Check, ChevronDown } from 'lucide-react';

export interface SelectOption<T extends string> {
  value: T;
  label: string;
}

interface CustomSelectProps<T extends string> {
  id?: string;
  value: T;
  options: Array<SelectOption<T>>;
  onChange: (next: T) => void;
  ariaLabel: string;
  disabled?: boolean;
}

/** Raycast/Linear floating listbox dropdown replacing native OS <select> menus. */
export function CustomSelect<T extends string>({
  id,
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
}: CustomSelectProps<T>) {
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(() =>
    Math.max(0, options.findIndex((o) => o.value === value)),
  );
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const listboxId = useId();

  useEffect(() => {
    if (!open) {
      return;
    }
    const idx = options.findIndex((o) => o.value === value);
    if (idx >= 0) {
      setActiveIndex(idx);
    }

    const onPointerDown = (event: PointerEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener('pointerdown', onPointerDown);
    return () => document.removeEventListener('pointerdown', onPointerDown);
  }, [open, options, value]);

  const currentLabel =
    options.find((opt) => opt.value === value)?.label ?? options[0]?.label ?? '';

  const commit = (idx: number) => {
    const opt = options[idx];
    if (opt) {
      onChange(opt.value);
    }
    setOpen(false);
    triggerRef.current?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (disabled) {
      return;
    }
    if (event.key === 'Escape') {
      if (open) {
        event.preventDefault();
        event.stopPropagation();
        setOpen(false);
        triggerRef.current?.focus();
      }
      return;
    }
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      if (!open) {
        setOpen(true);
      } else {
        setActiveIndex((prev) => (prev + 1) % options.length);
      }
      return;
    }
    if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (!open) {
        setOpen(true);
      } else {
        setActiveIndex((prev) => (prev - 1 + options.length) % options.length);
      }
      return;
    }
    if (event.key === 'Home' && open) {
      event.preventDefault();
      setActiveIndex(0);
      return;
    }
    if (event.key === 'End' && open) {
      event.preventDefault();
      setActiveIndex(Math.max(0, options.length - 1));
      return;
    }
    if ((event.key === 'Enter' || event.key === ' ') && open) {
      event.preventDefault();
      commit(activeIndex);
    }
  };

  return (
    <div ref={wrapRef} className="custom-select" onKeyDown={handleKeyDown}>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        role="combobox"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listboxId}
        disabled={disabled}
        className={`custom-select-trigger${open ? ' open' : ''}`}
        onClick={() => setOpen((prev) => !prev)}
      >
        <span className="truncate">{currentLabel}</span>
        <ChevronDown size={14} aria-hidden="true" className="custom-select-chevron" />
      </button>

      {open && (
        <div
          id={listboxId}
          role="listbox"
          aria-label={ariaLabel}
          className="custom-select-menu"
        >
          {options.map((opt, idx) => {
            const selected = opt.value === value;
            const highlighted = idx === activeIndex;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={selected}
                className={`custom-select-option${selected ? ' selected' : ''}${highlighted ? ' highlighted' : ''}`}
                onMouseEnter={() => setActiveIndex(idx)}
                onClick={() => commit(idx)}
              >
                <span className="truncate">{opt.label}</span>
                {selected && <Check size={14} aria-hidden="true" />}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
