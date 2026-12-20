interface CustomProgressProps {
  value?: number;
  max?: number;
  ariaLabel: string;
}

/** Sleek gradient progress bar replacing native browser <progress> elements. */
export function CustomProgress({
  value,
  max = 100,
  ariaLabel,
}: CustomProgressProps) {
  const isDeterminate = value != null && Number.isFinite(value) && max > 0;
  const clamped = isDeterminate
    ? Math.max(0, Math.min(100, Math.round((value / max) * 100)))
    : undefined;

  return (
    <div
      role="progressbar"
      aria-label={ariaLabel}
      aria-valuemin={0}
      aria-valuemax={max}
      aria-valuenow={clamped}
      className="custom-progress-track"
    >
      {isDeterminate ? (
        <div
          className="custom-progress-fill"
          style={{ inlineSize: `${clamped}%` }}
        />
      ) : (
        <div className="custom-progress-indeterminate" aria-hidden="true" />
      )}
    </div>
  );
}
