import type { InstalledApp, Locale, SortDirection, SortField } from '../types';

const collators: Record<Locale, Intl.Collator> = {
  'zh-TW': new Intl.Collator('zh-Hant', { numeric: true, sensitivity: 'base' }),
  en: new Intl.Collator('en', { numeric: true, sensitivity: 'base' }),
};

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B';
  }
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const exp = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const val = bytes / Math.pow(1024, exp);
  const digits = exp === 0 ? 0 : val >= 100 ? 0 : val >= 10 ? 1 : 2;
  return `${val.toFixed(digits)} ${units[exp]}`;
}

export function formatDate(iso: string | null, locale: Locale, fallback = '—'): string {
  if (!iso) {
    return fallback;
  }
  const date = new Date(iso.length === 10 ? `${iso}T00:00:00` : iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return new Intl.DateTimeFormat(locale === 'zh-TW' ? 'zh-TW' : 'en-US', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
  }).format(date);
}

export function formatTimestamp(iso: string, locale: Locale): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return new Intl.DateTimeFormat(locale === 'zh-TW' ? 'zh-TW' : 'en-US', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  }).format(date);
}

export function sortApps(
  apps: InstalledApp[],
  field: SortField,
  direction: SortDirection,
  locale: Locale,
): InstalledApp[] {
  const factor = direction === 'ascending' ? 1 : -1;
  const collator = collators[locale];

  return [...apps].sort((a, b) => {
    switch (field) {
      case 'sizeBytes':
        return factor * (a.sizeBytes - b.sizeBytes);
      case 'installDate': {
        const ta = a.installDate ? Date.parse(a.installDate) : 0;
        const tb = b.installDate ? Date.parse(b.installDate) : 0;
        return factor * (ta - tb);
      }
      case 'publisher':
        return factor * collator.compare(a.publisher, b.publisher);
      case 'version':
        return factor * collator.compare(a.version, b.version);
      case 'name':
      default:
        return factor * collator.compare(a.name, b.name);
    }
  });
}

export function getAppInitials(name: string): string {
  const cleaned = name.trim();
  if (!cleaned) {
    return '?';
  }
  const parts = cleaned
    .split(/[\s\-_]+/)
    .map((p) => p.replace(/[^a-zA-Z0-9\u4e00-\u9fff]/g, ''))
    .filter(Boolean);
  if (parts.length >= 2) {
    return (parts[0][0] + parts[1][0]).toUpperCase();
  }
  const single = parts[0] ?? cleaned;
  return single.slice(0, 2).toUpperCase();
}

const GLYPH_PALETTES = [
  'glyph-slate',
  'glyph-ocean',
  'glyph-teal',
  'glyph-amber',
  'glyph-steel',
] as const;

export function getGlyphClass(name: string, broken: boolean): string {
  if (broken) {
    return 'glyph-coral';
  }
  let hash = 0;
  for (let i = 0; i < name.length; i++) {
    hash = (hash * 31 + name.charCodeAt(i)) >>> 0;
  }
  return GLYPH_PALETTES[hash % GLYPH_PALETTES.length];
}

export function formatPlatformLabel(os: string): string {
  switch (os.toLowerCase()) {
    case 'windows':
      return 'Windows';
    case 'macos':
      return 'macOS';
    case 'linux':
      return 'Linux';
    default:
      return os;
  }
}

export function formatBrokenReason(
  reason: string | null,
  labels: {
    installDirMissing: string;
    uninstallerMissing: string;
    targetExecMissing: string;
  },
  fallback: string,
): string {
  if (!reason) {
    return fallback;
  }
  const mappings: Array<[string, string]> = [
    ['Install directory missing:', labels.installDirMissing],
    ['Uninstaller executable missing:', labels.uninstallerMissing],
    ['Target executable missing:', labels.targetExecMissing],
  ];
  for (const [prefix, localized] of mappings) {
    if (reason.startsWith(prefix)) {
      return `${localized}${reason.slice(prefix.length).trim()}`;
    }
  }
  return reason;
}
