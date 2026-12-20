import { useEffect, useRef, type ChangeEvent } from 'react';

interface CustomCheckboxProps {
  checked: boolean;
  indeterminate?: boolean;
  onChange: (event: ChangeEvent<HTMLInputElement>) => void;
  disabled?: boolean;
  ariaLabel?: string;
  size?: 'sm' | 'md';
  id?: string;
  className?: string;
}

/** Custom Raycast/Linear rounded checkbox with gradient fill, SVG mask mark, and zero native chrome. */
export function CustomCheckbox({
  checked,
  indeterminate = false,
  onChange,
  disabled = false,
  ariaLabel,
  size = 'md',
  id,
  className,
}: CustomCheckboxProps) {
  const ref = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (ref.current) {
      ref.current.indeterminate = indeterminate;
    }
  }, [indeterminate]);

  const cls = [
    'aether-checkbox',
    size === 'sm' ? 'sm' : '',
    className ?? '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <input
      ref={ref}
      id={id}
      type="checkbox"
      className={cls}
      checked={checked}
      disabled={disabled}
      aria-label={ariaLabel}
      onChange={onChange}
    />
  );
}
