import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { App } from '../App';
import { I18nProvider } from '../i18n';
import { bridge, resetMockBridgeState } from '../lib/bridge';

describe('AetherUninstallTool UI', () => {
  beforeEach(() => {
    localStorage.clear();
    resetMockBridgeState();
    vi.restoreAllMocks();
  });

  it('renders applications with native icons, searches, switches language without rescanning, and opens leftover modal', async () => {
    const listSpy = vi.spyOn(bridge, 'listInstalledApps');

    const { container } = render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(screen.getAllByText('Blender').length).toBeGreaterThan(0);
    });

    await waitFor(() => {
      expect(container.querySelectorAll('img.app-icon-img').length).toBeGreaterThan(0);
    });
    expect(listSpy).toHaveBeenCalledTimes(1);

    // Search filters list down cleanly
    const search = screen.getByLabelText('搜尋應用程式');
    fireEvent.change(search, { target: { value: 'Obsidian' } });
    await waitFor(() => {
      expect(screen.queryByText('Visual Studio Code')).not.toBeInTheDocument();
      expect(screen.getAllByText('Obsidian').length).toBeGreaterThan(0);
    });

    // Open leftover scan modal for Obsidian
    fireEvent.click(screen.getByRole('button', { name: '掃描殘留 Obsidian' }));
    await waitFor(() => {
      expect(screen.getByText(/深度殘留掃描 — Obsidian/)).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: '取消' }));

    // Toggle language to English — MUST NOT re-invoke listInstalledApps
    fireEvent.click(screen.getByRole('button', { name: '切換至英文介面' }));
    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Installed Applications' })).toBeInTheDocument();
    });
    expect(listSpy).toHaveBeenCalledTimes(1);
  });

  it('navigates to Broken Entries, Logs & Backups, and Settings (with update controls)', async () => {
    render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(screen.getAllByText('Blender').length).toBeGreaterThan(0);
    });

    // Broken Entries shows localized reason in zh-TW
    const brokenNavBtn = screen
      .getAllByRole('button', { name: /失效項目/ })
      .find((el) => el.classList.contains('nav-item'));
    expect(brokenNavBtn).toBeTruthy();
    fireEvent.click(brokenNavBtn!);
    expect(screen.getByText(/找不到安裝目錄：/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /日誌與備份/ }));
    expect(screen.getByRole('heading', { name: '操作日誌與安全備份' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: /安全備份/ }));
    expect(screen.getByText('Discord')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /偏好設定/ }));
    expect(screen.getByRole('heading', { name: '偏好設定與安全防護' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '深色' })).toBeInTheDocument();
    expect(await screen.findByRole('button', { name: '立即檢查更新' })).toBeInTheDocument();
  });
});
