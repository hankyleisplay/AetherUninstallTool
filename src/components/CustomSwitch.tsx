import type { ChangeEvent } from 'react';

interface CustomSwitchProps {
  checked: boolean;
  onChange: (event: ChangeEvent<HTMLInputElement>) => void;
  disabled?: boolean;
  ariaLabel?: string;
  id?: string;
  className?: string;
}

/** Custom pill toggle switch styled with appearance:none and springy jelly thumb physics. */
export function CustomSwitch({
  checked,
  onChange,
  disabled = false,
  ariaLabel,
  id,
  className,
}: CustomSwitchProps) {
  const cls = ['aether-switch', className ?? ''].filter(Boolean).join(' ');
  return (
    <input
      id={id}
      type="checkbox"
      role="switch"
      className={cls}
      checked={checked}
      disabled={disabled}
      aria-label={ariaLabel}
      onChange={onChange}
    />
  );
}
