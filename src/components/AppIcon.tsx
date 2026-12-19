import { useState } from 'react';
import { getAppInitials, getGlyphClass } from '../lib/format';

interface AppIconProps {
  name: string;
  isBroken: boolean;
  iconUrl?: string;
  size?: 'sm' | 'lg';
}

/** Renders the native extracted app icon with automatic fallback to monogram glyph. */
export function AppIcon({ name, isBroken, iconUrl, size = 'sm' }: AppIconProps) {
  const [failedUrl, setFailedUrl] = useState<string | null>(null);

  if (iconUrl && failedUrl !== iconUrl) {
    return (
      <img
        src={iconUrl}
        alt=""
        aria-hidden="true"
        className={`app-icon-img${size === 'lg' ? ' lg' : ''}`}
        onError={() => setFailedUrl(iconUrl)}
      />
    );
  }

  return (
    <span
      className={`app-glyph${size === 'lg' ? ' lg' : ''} ${getGlyphClass(name, isBroken)}`}
      aria-hidden="true"
    >
      {getAppInitials(name)}
    </span>
  );
}
