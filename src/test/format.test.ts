import { describe, expect, it } from 'vitest';
import {
  calcRelativeSizePercent,
  formatAppSubtitle,
  formatBytes,
  getAppInitials,
  sortApps,
} from '../lib/format';
import type { InstalledApp } from '../types';

const sample = (id: string, name: string, sizeBytes: number): InstalledApp => ({
  id,
  name,
  publisher: 'Acme',
  version: '1.0.0',
  installDate: '2026-06-01',
  sizeBytes,
  source: 'desktopEntry',
  installLocation: null,
  uninstallCommand: null,
  quietUninstallCommand: null,
  registryKey: null,
  bundleOrPackageId: null,
  desktopFile: null,
  isSystem: false,
  isBroken: false,
  brokenReason: null,
  platform: 'linux',
});

describe('format helpers', () => {
  it('formats byte sizes cleanly', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1024)).toBe('1.00 KB');
    expect(formatBytes(25 * 1024 * 1024)).toBe('25.0 MB');
    expect(formatBytes(1.5 * 1024 * 1024 * 1024)).toBe('1.50 GB');
  });

  it('extracts app initials', () => {
    expect(getAppInitials('Visual Studio Code')).toBe('VS');
    expect(getAppInitials('Blender')).toBe('BL');
    expect(getAppInitials('7-Zip')).toBe('7Z');
  });

  it('sorts apps by size and natural name order', () => {
    const items = [sample('1', 'App 10', 100), sample('2', 'App 2', 500), sample('3', 'Alpha', 300)];
    expect(sortApps(items, 'sizeBytes', 'descending', 'en').map((a) => a.id)).toEqual(['2', '3', '1']);
    expect(sortApps(items, 'name', 'ascending', 'en').map((a) => a.name)).toEqual([
      'Alpha',
      'App 2',
      'App 10',
    ]);
  });

  it('formats clean subtitles without GUIDs and computes relative size percentages', () => {
    expect(formatAppSubtitle('Win32', '131.0.6778.204')).toBe('Win32 · 131.0.6778.204');
    expect(formatAppSubtitle('Store / Appx', '0.0.0')).toBe('Store / Appx');
    expect(formatAppSubtitle('MSI', '')).toBe('MSI');

    expect(calcRelativeSizePercent(1000, 1000)).toBe(100);
    expect(calcRelativeSizePercent(500, 1000)).toBe(50);
    expect(calcRelativeSizePercent(1, 1000)).toBe(3);
    expect(calcRelativeSizePercent(0, 1000)).toBe(0);
    expect(calcRelativeSizePercent(100, 0)).toBe(0);
  });
});
