import { beforeEach, describe, expect, it } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { App } from '../App';
import { I18nProvider } from '../i18n';
import { resetMockBridgeState } from '../lib/bridge';

describe('AetherUninstallTool UI', () => {
  beforeEach(() => {
    localStorage.clear();
    resetMockBridgeState();
  });

  it('renders applications, searches, switches language, and opens leftover modal', async () => {
    render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(screen.getAllByText('Blender').length).toBeGreaterThan(0);
    });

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

    // Toggle language to English
    fireEvent.click(screen.getByRole('button', { name: '切換至英文介面' }));
    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Installed Applications' })).toBeInTheDocument();
    });
  });

  it('navigates to Logs & Backups and Settings views', async () => {
    render(
      <I18nProvider>
        <App />
      </I18nProvider>,
    );

    await waitFor(() => {
      expect(screen.getAllByText('Blender').length).toBeGreaterThan(0);
    });

    fireEvent.click(screen.getByRole('button', { name: /日誌與備份/ }));
    expect(screen.getByRole('heading', { name: '操作日誌與安全備份' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: /安全備份/ }));
    expect(screen.getByText('Discord')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /偏好設定/ }));
    expect(screen.getByRole('heading', { name: '偏好設定與安全防護' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '深色' })).toBeInTheDocument();
  });
});
