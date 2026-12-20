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
  'glyph-indigo',
  'glyph-cobalt',
  'glyph-teal',
  'glyph-emerald',
  'glyph-amber',
  'glyph-rose',
  'glyph-violet',
  'glyph-cyan',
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

/** Formats the clean card-row subtitle: "Source · Version" without GUIDs. */
export function formatAppSubtitle(sourceLabel: string, version: string): string {
  const cleanVersion = version.trim();
  if (!cleanVersion || cleanVersion === '0.0.0') {
    return sourceLabel;
  }
  return `${sourceLabel} · ${cleanVersion}`;
}

/** Returns relative disk footprint width percentage (0 for 0 bytes, 3..100 otherwise). */
export function calcRelativeSizePercent(sizeBytes: number, maxSizeBytes: number): number {
  if (!Number.isFinite(sizeBytes) || !Number.isFinite(maxSizeBytes) || sizeBytes <= 0 || maxSizeBytes <= 0) {
    return 0;
  }
  if (sizeBytes >= maxSizeBytes) {
    return 100;
  }
  return Math.max(3, Math.min(100, Math.round((sizeBytes / maxSizeBytes) * 100)));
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

function alnumLower(raw: string): string {
  return raw.toLowerCase().replace(/[^a-z0-9]/g, '');
}

/** Defense-in-depth self-exclusion so Aether Uninstaller never appears in its own list. */
export function isSelfApp(app: InstalledApp): boolean {
  const nameNorm = alnumLower(app.name);
  if (nameNorm === 'aetheruninstaller' || nameNorm === 'aetheruninstalltool') {
    return true;
  }
  if (app.bundleOrPackageId) {
    const pkgNorm = alnumLower(app.bundleOrPackageId);
    if (
      pkgNorm === 'comhankyleisplayaetheruninstalltool' ||
      pkgNorm === 'aetheruninstaller' ||
      pkgNorm === 'aetheruninstalltool'
    ) {
      return true;
    }
  }
  if (app.registryKey) {
    const last = app.registryKey.replace(/\\+$/, '').split('\\').pop() ?? '';
    const lastNorm = alnumLower(last);
    if (lastNorm === 'aetheruninstaller' || lastNorm === 'aetheruninstalltool') {
      return true;
    }
  }
  return false;
}

/** Isolates harmless demo/sandbox fixtures into the dedicated Test Sandbox sidebar menu. */
export function isDemoApp(app: InstalledApp): boolean {
  if (app.publisher.trim().toLowerCase() === 'aether test lab') {
    return true;
  }
  const hay = [
    app.id,
    app.name,
    app.bundleOrPackageId ?? '',
    app.registryKey ?? '',
    app.installLocation ?? '',
  ]
    .join(' ')
    .toLowerCase();
  return (
    hay.includes('aethertestdemo') ||
    hay.includes('aetherbrokendemo') ||
    hay.includes('aether test demo') ||
    hay.includes('aether broken path demo') ||
    hay.includes('aether-test-demo') ||
    hay.includes('aether-broken-demo')
  );
}
