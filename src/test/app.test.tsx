import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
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

  it('uses Recommended Mode for Windows Win32 uninstall, hides irrelevant package-manager options, shows single safety warning when backup/trash disabled, and persists preferences', async () => {
    const { container } = render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(within(screen.getByRole('list')).getByText('Obsidian')).toBeInTheDocument();
    });

    fireEvent.click(within(screen.getByRole('list')).getByText('Obsidian'));
    const inspector = container.querySelector('aside.inspector-drawer') as HTMLElement;
    fireEvent.click(within(inspector).getByRole('button', { name: '解除安裝' }));

    const modal = screen.getByText('確認解除安裝').closest('dialog') as HTMLElement;
    expect(modal).toBeTruthy();

    // Single target card shows Obsidian info ONCE without duplicating title + row
    expect(within(modal).getAllByText('Obsidian')).toHaveLength(1);
    expect(modal).toHaveTextContent('Win32 · 1.7.7');
    expect(modal).toHaveTextContent(
      '將以推薦方式解除安裝：先建立安全備份、殘留檔優先移至資源回收筒，完成後自動掃描殘留檔案。',
    );
    expect(within(modal).getByRole('button', { name: '取消' })).toBeInTheDocument();
    expect(within(modal).getByRole('button', { name: '開始解除安裝' })).toBeInTheDocument();

    // Default view MUST NOT leak package-manager names, technical flags, or collapsed options
    for (const forbidden of [
      'APT',
      'Snap',
      'Flatpak',
      'Homebrew',
      '/qn',
      '--noninteractive',
      'AppImage',
      '.app',
      '靜默解除安裝',
      '同時移除套件設定檔',
    ]) {
      expect(modal.textContent).not.toContain(forbidden);
    }

    // Expand Advanced Options -> reveals Silent uninstall + warning, still hides Purge config for Win32
    const toggleBtn = within(modal).getByRole('button', { name: /進階選項/ });
    expect(toggleBtn).toHaveAttribute('aria-expanded', 'false');
    fireEvent.click(toggleBtn);
    expect(toggleBtn).toHaveAttribute('aria-expanded', 'true');

    expect(within(modal).getByText('靜默解除安裝')).toBeInTheDocument();
    expect(within(modal).getByText(/可能不會顯示/)).toBeInTheDocument();
    expect(within(modal).queryByText('同時移除套件設定檔')).not.toBeInTheDocument();
    for (const forbiddenPkg of ['APT', 'Snap', 'Flatpak', 'Homebrew']) {
      expect(modal.textContent).not.toContain(forbiddenPkg);
    }

    // Disabling backup shows a single safety warning
    const backupCheckbox = within(modal).getByLabelText(/建立安全還原備份/) as HTMLInputElement;
    expect(backupCheckbox.checked).toBe(true);
    fireEvent.click(backupCheckbox);
    await waitFor(() => {
      expect(within(modal).getByRole('alert')).toHaveTextContent('您已關閉「安全備份」');
    });

    // Also disabling Trash updates to a single consolidated warning (NOT two stacked alerts)
    const trashCheckbox = within(modal).getByLabelText(/優先移至資源回收筒/) as HTMLInputElement;
    expect(trashCheckbox.checked).toBe(true);
    fireEvent.click(trashCheckbox);
    await waitFor(() => {
      const alerts = within(modal).getAllByRole('alert');
      expect(alerts).toHaveLength(1);
      expect(alerts[0]).toHaveTextContent('您已關閉「安全備份」與「移至資源回收筒」');
    });

    // Close and reopen -> Advanced Options collapses again, but disabled preferences persist
    fireEvent.click(within(modal).getByRole('button', { name: '取消' }));
    await waitFor(() => {
      expect(screen.queryByText('確認解除安裝')).not.toBeInTheDocument();
    });

    fireEvent.click(within(inspector).getByRole('button', { name: '解除安裝' }));
    const reopenedModal = screen.getByText('確認解除安裝').closest('dialog') as HTMLElement;
    const reopenedToggle = within(reopenedModal).getByRole('button', { name: /進階選項/ });
    expect(reopenedToggle).toHaveAttribute('aria-expanded', 'false');
    expect(within(reopenedModal).getByRole('alert')).toHaveTextContent(
      '您已關閉「安全備份」與「移至資源回收筒」',
    );

    fireEvent.click(reopenedToggle);
    expect(
      (within(reopenedModal).getByLabelText(/建立安全還原備份/) as HTMLInputElement).checked,
    ).toBe(false);
    expect(
      (within(reopenedModal).getByLabelText(/優先移至資源回收筒/) as HTMLInputElement).checked,
    ).toBe(false);

    // One-click reset restores Recommended Mode and clears warning
    fireEvent.click(within(reopenedModal).getByRole('button', { name: '恢復推薦設定' }));
    await waitFor(() => {
      expect(within(reopenedModal).queryByRole('alert')).not.toBeInTheDocument();
      expect(reopenedModal).toHaveTextContent(
        '將以推薦方式解除安裝：先建立安全備份、殘留檔優先移至資源回收筒，完成後自動掃描殘留檔案。',
      );
    });
  });

  it('shows purge config option for Flatpak apps inside Advanced Options and unified summary for batch uninstall', async () => {
    const { container } = render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(within(screen.getByRole('list')).getByText('Blender')).toBeInTheDocument();
    });

    // Flatpak app (Blender) exposes purge option only inside expanded Advanced Options
    fireEvent.click(within(screen.getByRole('list')).getByText('Blender'));
    const inspector = container.querySelector('aside.inspector-drawer') as HTMLElement;
    fireEvent.click(within(inspector).getByRole('button', { name: '解除安裝' }));

    const singleModal = screen.getByText('確認解除安裝').closest('dialog') as HTMLElement;
    expect(within(singleModal).queryByText('同時移除套件設定檔')).not.toBeInTheDocument();
    fireEvent.click(within(singleModal).getByRole('button', { name: /進階選項/ }));
    expect(within(singleModal).getByText('同時移除套件設定檔')).toBeInTheDocument();
    expect(singleModal).toHaveTextContent('Flatpak');

    fireEvent.click(within(singleModal).getByRole('button', { name: '取消' }));
    fireEvent.click(within(inspector).getByRole('button', { name: '關閉詳情面板' }));

    // Batch uninstall displays "N 個程式 · 共 X" with unified recommended summary
    fireEvent.click(screen.getByRole('button', { name: '批次選取' }));
    const listEl = screen.getByRole('list');
    const items = within(listEl).getAllByRole('listitem');
    const obsidianRow = items.find((el) => el.getAttribute('data-app-id') === 'win32:obsidian')!;
    const chromeRow = items.find((el) => el.getAttribute('data-app-id') === 'win32:chrome')!;

    fireEvent.click(obsidianRow.querySelector('input[type="checkbox"]')!);
    fireEvent.click(chromeRow.querySelector('input[type="checkbox"]')!);

    fireEvent.click(screen.getByRole('button', { name: /批次解除安裝/ }));

    const batchModal = screen.getByText('確認批次解除安裝').closest('dialog') as HTMLElement;
    expect(batchModal).toHaveTextContent(/2 個程式 · 共 /);
    expect(batchModal).toHaveTextContent(
      '將以推薦方式解除安裝：先建立安全備份、可回收檔案優先移至資源回收筒。',
    );
    expect(batchModal.textContent).not.toContain('同時移除套件設定檔');
  });

  it('shows waiting progress during uninstall and supports non-destructive cancel wait without opening leftovers', async () => {
    const progressRef: {
      handler: ((evt: {
        appId: string;
        appName: string;
        stage: 'launching' | 'waitingForProcess' | 'verifyingRemoval' | 'settling';
        currentIndex: number;
        totalCount: number;
        activeProcesses: number;
        elapsedSecs: number;
        timeoutSecs: number;
      }) => void) | null;
    } = { handler: null };

    vi.spyOn(bridge, 'onUninstallProgress').mockImplementation(async (handler) => {
      progressRef.handler = handler;
      return () => {};
    });

    let resolveUninstall!: (value: {
      appId: string;
      appName: string;
      success: boolean;
      exitCode: number | null;
      message: string;
      stdout: string;
      stderr: string;
      dryRun: boolean;
      waitStatus: 'cancelledByUser';
    }) => void;

    vi.spyOn(bridge, 'uninstallApp').mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveUninstall = resolve;
        }),
    );

    const cancelSpy = vi.spyOn(bridge, 'cancelUninstallWait').mockImplementation(async () => {
      resolveUninstall({
        appId: 'win32:obsidian',
        appName: 'Obsidian',
        success: false,
        exitCode: null,
        message: 'Waiting cancelled by user; uninstaller continues in background',
        stdout: '',
        stderr: '',
        dryRun: false,
        waitStatus: 'cancelledByUser',
      });
    });

    const scanSpy = vi.spyOn(bridge, 'scanLeftovers');

    const { container } = render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(within(screen.getByRole('list')).getByText('Obsidian')).toBeInTheDocument();
    });

    fireEvent.click(within(screen.getByRole('list')).getByText('Obsidian'));
    const inspector = container.querySelector('aside.inspector-drawer') as HTMLElement;
    fireEvent.click(within(inspector).getByRole('button', { name: '解除安裝' }));

    const modal = screen.getByText('確認解除安裝').closest('dialog') as HTMLElement;
    fireEvent.click(within(modal).getByRole('button', { name: '開始解除安裝' }));

    await waitFor(() => {
      expect(within(modal).getByText('正在等待解除安裝完成…')).toBeInTheDocument();
      expect(within(modal).getByRole('button', { name: '取消等待' })).toBeInTheDocument();
    });

    act(() => {
      progressRef.handler?.({
        appId: 'win32:obsidian',
        appName: 'Obsidian',
        stage: 'waitingForProcess',
        currentIndex: 1,
        totalCount: 1,
        activeProcesses: 2,
        elapsedSecs: 4,
        timeoutSecs: 0,
      });
    });

    await waitFor(() => {
      expect(within(modal).getByText('偵測到 2 個相關程序執行中 · 已等待 4 秒')).toBeInTheDocument();
    });

    expect(
      within(modal).getByText('取消只會停止等待，不會中斷解除安裝程式本身'),
    ).toBeInTheDocument();

    fireEvent.click(within(modal).getByRole('button', { name: '取消等待' }));

    await waitFor(() => {
      expect(cancelSpy).toHaveBeenCalledTimes(1);
      expect(within(modal).getByText('已停止等待解除安裝')).toBeInTheDocument();
    });

    // Leftover scan MUST NOT start automatically when wait was cancelled
    expect(scanSpy).not.toHaveBeenCalled();
    expect(within(screen.getByRole('list')).getByText('Obsidian')).toBeInTheDocument();
  });

  it('prompts user when verification times out and supports Continue Waiting before scanning leftovers', async () => {
    vi.spyOn(bridge, 'uninstallApp').mockResolvedValue({
      appId: 'win32:obsidian',
      appName: 'Obsidian',
      success: false,
      exitCode: 0,
      message: 'Uninstaller exited, but the app still appears installed after 60s',
      stdout: '',
      stderr: '',
      dryRun: false,
      waitStatus: 'timedOut',
    });

    const waitAgainSpy = vi
      .spyOn(bridge, 'waitForUninstallCompletion')
      .mockResolvedValue({
        appId: 'win32:obsidian',
        appName: 'Obsidian',
        success: true,
        exitCode: 0,
        message: 'Successfully uninstalled Obsidian',
        stdout: '',
        stderr: '',
        dryRun: false,
        waitStatus: 'verified',
      });

    const { container } = render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(within(screen.getByRole('list')).getByText('Obsidian')).toBeInTheDocument();
    });

    fireEvent.click(within(screen.getByRole('list')).getByText('Obsidian'));
    const inspector = container.querySelector('aside.inspector-drawer') as HTMLElement;
    fireEvent.click(within(inspector).getByRole('button', { name: '解除安裝' }));

    const modal = screen.getByText('確認解除安裝').closest('dialog') as HTMLElement;
    fireEvent.click(within(modal).getByRole('button', { name: '開始解除安裝' }));

    await waitFor(() => {
      expect(within(modal).getByText('解除安裝可能尚未完成')).toBeInTheDocument();
      expect(within(modal).getByRole('button', { name: '繼續等待' })).toBeInTheDocument();
      expect(within(modal).getByRole('button', { name: '先掃描殘留' })).toBeInTheDocument();
    });

    // Leftover modal must NOT be open yet on timeout
    expect(screen.queryByText(/深度殘留掃描 — Obsidian/)).not.toBeInTheDocument();

    fireEvent.click(within(modal).getByRole('button', { name: '繼續等待' }));

    await waitFor(() => {
      expect(waitAgainSpy).toHaveBeenCalledTimes(1);
      expect(screen.getByText(/深度殘留掃描 — Obsidian/)).toBeInTheDocument();
    });
  });
});
