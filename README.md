# Aether Uninstaller

跨平台現代化應用程式解除安裝與深度清理工具，使用 **Tauri v2（Rust 後端）** 與 **React 19 + TypeScript + Vite + Vanilla CSS** 建置。

A modern cross-platform application uninstaller and leftover cleaner built with **Tauri v2 (Rust)** and **React 19 + TypeScript + Vite + Vanilla CSS**.

---

## 核心功能 / Features

- **跨平台支援 / Cross-Platform Scanning**
  - **Windows**：Win32 / MSI 登錄檔解除安裝項目（64 / 32 位元）、Microsoft Store / Appx 套件、登錄檔與 AppData 殘留掃描、`reg export` 備份還原。
  - **macOS**：`/Applications` 與 `~/Applications` `.app` 套件、Homebrew Cask、`Info.plist` 中繼資料解析與 `~/Library/*` 深度殘留清理。
  - **Linux**：Flatpak、Snap、APT/DEB、`.desktop` 啟動檔與 `~/Applications/*.AppImage`，並偵測目標執行檔遺失的失效項目。
- **深度殘留掃描 / Deep Leftover Scanner**
  - 自動套用停用詞與識別碼比對策略，降低誤判風險。
  - 依風險等級分類（**安全 / Safe**、**注意 / Caution**、**高風險 / High Risk**），預設僅勾選安全與注意項目，刪除前可完整預覽。
- **安全防護機制 / Safety Guards**
  - 嚴格路徑與登錄檔機碼防護，禁止刪除作業系統根目錄、`$HOME`、`.config`、`Library` 等受保護路徑與 `..` 路徑穿越。
  - **回收筒優先 / Trash-first**：預設移至系統資源回收筒／垃圾桶，若失敗將明確中止並報錯，不會靜默永久刪除。
  - **本機備份快照與還原 / Local Snapshots & Restore**：刪除前自動將設定檔、啟動檔與登錄機碼保存為本機快照（快取目錄單筆上限 100 MB），隨時可還原。
  - **模擬執行模式（Dry-Run）**：可先行預覽並記錄操作結果，不對磁碟造成任何變更。
- **批次處理與強制移除 / Batch & Force Remove**
  - 支援多選批次解除安裝、批次清除失效項目、強制移除頑固程式及完整操作日誌（JSONL）匯出。
- **雙語介面與主題切換 / Bilingual & Theme Support**
  - 支援 **繁體中文** / **English** 即時切換。
  - 完整支援系統預設、淺色、深色三態色彩主題（防止閃白並同步 OS 偏好變化）。

---

## 本機開發 / Local Development

### 前置需求 / Prerequisites

- Node.js 22+ 與 `pnpm`
- Rust (stable 1.92+)
- Linux 建置相依套件（Ubuntu/Debian）：
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev
  ```

### 指令 / Commands

```bash
# 安裝前端依賴 / Install dependencies
pnpm install

# 執行前端單元測試 / Run frontend tests
pnpm test

# 型別檢查與建置前端 / Type-check and build frontend
pnpm build

# 啟動純瀏覽器預覽（使用模擬資料）/ Browser preview with mock adapter
pnpm dev

# 啟動 Tauri 桌面應用程式 / Launch Tauri desktop app
pnpm tauri dev

# 執行 Rust 單元測試 / Run Rust backend unit tests
cargo test --manifest-path src-tauri/Cargo.toml

# 打包原生安裝檔 / Build native release bundles
pnpm tauri build
```

---

## 授權 / License

本專案採用 [GNU General Public License v3.0](LICENSE) 授權。
