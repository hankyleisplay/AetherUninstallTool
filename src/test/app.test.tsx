import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { App } from '../App';
import { I18nProvider } from '../i18n';
import { bridge, resetMockBridgeState } from '../lib/bridge';

describe('AetherUninstallTool UI', () => {
  beforeEach(() => {
    localStorage.clear();
    resetMockBridgeState();
    vi.restoreAllMocks();
  });

  it('renders clean card list without GUIDs or Publisher column, hides system GUID Appx by default, opens slide-in Inspector, and switches language without rescanning', async () => {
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

    const listEl = screen.getByRole('list');
    const items = within(listEl).getAllByRole('listitem');
    // Default sort is sizeBytes descending -> Blender is first (largest, 100% bar)
    expect(items[0]).toHaveTextContent('Blender');
    const firstBar = items[0].querySelector('.size-bar-fill') as HTMLElement | null;
    expect(firstBar?.style.inlineSize).toBe('100%');

    // System GUID Appx MUST be hidden by default
    expect(
      within(listEl).queryByText('1527c705-839a-4832-9118-54d4bd6a0c89'),
    ).not.toBeInTheDocument();

    // No GUIDs and no Publisher column text inside list rows
    expect(listEl.textContent).not.toContain('{23170F69-40C1-2702-2409-000001000000}');
    expect(listEl.textContent).not.toContain('{44E83376-CE68-45EB-9B3C-1234567890AB}');
    expect(listEl.textContent).not.toContain('Google LLC');
    expect(listEl.textContent).not.toContain('Microsoft Corporation');

    // 7-Zip falls back to brand-colored monogram square (no mock image)
    const zipRow = items.find((el) => el.getAttribute('data-app-id') === 'msi:7zip');
    expect(zipRow).toBeTruthy();
    expect(zipRow!.querySelector('.app-glyph')).toBeInTheDocument();

    // Click 7-Zip -> slide-in Inspector opens and reveals GUID + Publisher + red Uninstall button
    fireEvent.click(zipRow!);
    const inspector = container.querySelector('aside.inspector-drawer') as HTMLElement;
    expect(inspector.getAttribute('data-open')).toBe('true');
    expect(inspector).toHaveTextContent('{23170F69-40C1-2702-2409-000001000000}');
    expect(inspector).toHaveTextContent('Igor Pavlov');

    const uninstallBtn = within(inspector).getByRole('button', { name: '解除安裝' });
    expect(uninstallBtn.className).toContain('btn-danger');
    const scanBtn = within(inspector).getByRole('button', { name: '掃描殘留檔案' });
    expect(scanBtn.className).toContain('btn-neutral');

    // Search filters list down cleanly and open leftover modal via Inspector
    const search = screen.getByLabelText('搜尋應用程式');
    fireEvent.change(search, { target: { value: 'Obsidian' } });
    await waitFor(() => {
      expect(within(screen.getByRole('list')).queryByText('Visual Studio Code')).not.toBeInTheDocument();
      expect(within(screen.getByRole('list')).getByText('Obsidian')).toBeInTheDocument();
    });

    fireEvent.click(within(screen.getByRole('list')).getByText('Obsidian'));
    fireEvent.click(within(inspector).getByRole('button', { name: '掃描殘留檔案' }));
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

    // Clear search and toggle "Show system components" switch -> GUID system app appears
    fireEvent.click(screen.getByRole('button', { name: 'Clear search' }));
    const sysSwitch = screen.getByRole('switch', { name: 'Show system components' });
    expect(sysSwitch).toHaveAttribute('aria-checked', 'false');
    fireEvent.click(sysSwitch);

    await waitFor(() => {
      expect(
        within(screen.getByRole('list')).getByText('1527c705-839a-4832-9118-54d4bd6a0c89'),
      ).toBeInTheDocument();
    });
    expect(listSpy).toHaveBeenCalledTimes(2);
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
    expect(
      within(screen.getByRole('list')).getByText(/找不到安裝目錄：/),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /日誌與備份/ }));
    expect(screen.getByRole('heading', { name: '操作日誌與安全備份' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: /安全備份/ }));
    expect(screen.getByText('Discord')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /偏好設定/ }));
    expect(screen.getByRole('heading', { name: '偏好設定與安全防護' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '深色' })).toBeInTheDocument();
    expect(await screen.findByRole('button', { name: '立即檢查更新' })).toBeInTheDocument();
  });

  it('isolates demo apps into Test Sandbox, uses custom controls with zero native select/progress/search-cancel, and displays Force Remove failure reasons', async () => {
    const forceSpy = vi.spyOn(bridge, 'forceRemoveApp').mockResolvedValue({
      appId: 'win32:obsidian',
      appName: 'Obsidian',
      removedPaths: [],
      failedItems: [
        {
          path: 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Obsidian',
          reason: 'Access is denied',
        },
      ],
      freedBytes: 0,
      backupId: null,
      dryRun: false,
    });

    const { container } = render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(screen.getAllByText('Blender').length).toBeGreaterThan(0);
    });

    // Demo apps MUST NOT appear in Applications list
    const mainList = screen.getByRole('list');
    expect(within(mainList).queryByText('Aether Test Demo')).not.toBeInTheDocument();
    expect(within(mainList).queryByText('Aether Broken Path Demo')).not.toBeInTheDocument();

    // Search box uses type="text" role="searchbox" and shows exactly ONE clear button
    const search = screen.getByRole('searchbox', { name: '搜尋應用程式' });
    expect(search).toHaveAttribute('type', 'text');
    fireEvent.change(search, { target: { value: 'Obsidian' } });
    expect(container.querySelectorAll('.search-clear-btn').length).toBe(1);
    fireEvent.click(screen.getByRole('button', { name: '清除搜尋' }));

    // Broken Entries excludes Aether Broken Path Demo
    const brokenNavBtn = screen
      .getAllByRole('button', { name: /失效項目/ })
      .find((el) => el.classList.contains('nav-item'));
    fireEvent.click(brokenNavBtn!);
    expect(within(screen.getByRole('list')).queryByText('Aether Broken Path Demo')).not.toBeInTheDocument();

    // Test Sandbox shows both demo apps, clears cleanly, and recreates them
    const demoNavBtn = screen
      .getAllByRole('button', { name: /測試沙盒/ })
      .find((el) => el.classList.contains('nav-item'));
    expect(demoNavBtn).toBeTruthy();
    fireEvent.click(demoNavBtn!);
    await waitFor(() => {
      expect(within(screen.getByRole('list')).getByText('Aether Test Demo')).toBeInTheDocument();
      expect(within(screen.getByRole('list')).getByText('Aether Broken Path Demo')).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: '清除所有樣本' }));
    await waitFor(() => {
      expect(screen.getByText('目前沒有測試樣本')).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: '建立測試樣本' }));
    await waitFor(() => {
      expect(within(screen.getByRole('list')).getByText('Aether Test Demo')).toBeInTheDocument();
    });

    // Logs & Backups uses custom combobox/listbox with zero native <select> elements
    fireEvent.click(screen.getByRole('button', { name: /日誌與備份/ }));
    expect(container.querySelector('select')).toBeNull();
    const combo = screen.getByRole('combobox', { name: '篩選狀態' });
    fireEvent.click(combo);
    expect(screen.getByRole('listbox')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('option', { name: '成功' }));
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();

    // Settings uses custom switches with zero native <progress> or raw unstyled checkboxes
    fireEvent.click(screen.getByRole('button', { name: /偏好設定/ }));
    const switches = container.querySelectorAll('input.aether-switch[role="switch"]');
    expect(switches.length).toBeGreaterThanOrEqual(6);

    // Force Remove displays failure reason and keeps app when 0 items were removed
    fireEvent.click(screen.getByRole('button', { name: /已安裝程式/ }));
    await waitFor(() => {
      expect(within(screen.getByRole('list')).getByText('Obsidian')).toBeInTheDocument();
    });
    fireEvent.click(within(screen.getByRole('list')).getByText('Obsidian'));
    const inspector = container.querySelector('aside.inspector-drawer') as HTMLElement;
    fireEvent.click(within(inspector).getByRole('button', { name: '強制移除與清理' }));
    await waitFor(() => {
      expect(screen.getByText(/強制移除 — Obsidian/)).toBeInTheDocument();
    });
    expect(container.querySelector('progress')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: '確認強制移除' }));
    await waitFor(() => {
      expect(forceSpy).toHaveBeenCalledTimes(1);
      expect(screen.getByText('Access is denied')).toBeInTheDocument();
    });
    fireEvent.click(screen.getAllByRole('button', { name: '關閉' })[0]);
    expect(within(screen.getByRole('list')).getByText('Obsidian')).toBeInTheDocument();
  });

  it('shows in-place update banner on startup and triggers downloadAndInstallUpdate on 1-click', async () => {
    vi.spyOn(bridge, 'checkForUpdates').mockResolvedValue({
      currentVersion: '0.4.3',
      latestVersion: '0.5.0',
      hasUpdate: true,
      releaseNotes: 'Seamless in-place upgrade test',
      releaseUrl: 'https://github.com/hankyleisplay/AetherUninstallTool/releases/tag/v0.5.0',
      publishedAt: '2026-12-25T00:00:00Z',
      assetName: 'Aether.Uninstaller_0.5.0_x64-setup.exe',
      assetSize: 12_345_678,
      downloadUrl:
        'https://github.com/hankyleisplay/AetherUninstallTool/releases/download/v0.5.0/Aether.Uninstaller_0.5.0_x64-setup.exe',
      expectedSha256: null,
    });
    const installSpy = vi.spyOn(bridge, 'downloadAndInstallUpdate').mockResolvedValue({
      launched: true,
      filePath: 'C:\\Temp\\Aether.Uninstaller_0.5.0_x64-setup.exe',
      message: 'In-place upgrade started; applying update and relaunching automatically',
      willExit: true,
    });

    render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    const updateNowBtn = await screen.findByRole('button', { name: '一鍵覆蓋更新' });
    expect(
      screen.getByText(/發現新版本 v0\.5\.0（目前 v0\.4\.3）/),
    ).toBeInTheDocument();

    fireEvent.click(updateNowBtn);

    await waitFor(() => {
      expect(installSpy).toHaveBeenCalledTimes(1);
      expect(installSpy).toHaveBeenCalledWith(
        'https://github.com/hankyleisplay/AetherUninstallTool/releases/download/v0.5.0/Aether.Uninstaller_0.5.0_x64-setup.exe',
        'Aether.Uninstaller_0.5.0_x64-setup.exe',
        null,
      );
    });
  });
});
