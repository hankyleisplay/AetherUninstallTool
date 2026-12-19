export function AetherMark({ size = 32 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      aria-hidden="true"
      className="brand-mark"
    >
      <defs>
        <linearGradient id="aetherMarkGrad" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#0f2942" />
          <stop offset="65%" stopColor="#0c6e9e" />
          <stop offset="100%" stopColor="#0ea5e9" />
        </linearGradient>
      </defs>
      <rect width="32" height="32" rx="8" fill="url(#aetherMarkGrad)" />
      <polygon points="16,6 8,25 12,25 18,10" fill="#f8fcff" />
      <polygon points="16,6 24,25 20,25 14,10" fill="#bae6fd" />
      <rect x="12" y="18.2" width="8" height="2.4" rx="1.2" fill="#ffffff" />
      <polygon points="23.2,7.2 24.1,8.7 25.6,9.6 24.1,10.5 23.2,12 22.3,10.5 20.8,9.6 22.3,8.7" fill="#e0f2fe" />
    </svg>
  );
}
