<div align="center">

<img src="src-tauri/icons/128x128.png" width="96" height="96" alt="Aether Uninstaller Logo" />

# Aether Uninstaller

**輕量、快速、安全的跨平台應用程式解除安裝與深度清理工具**  
*A fast, safe, modern cross-platform application uninstaller & leftover cleaner built with Tauri v2, Rust, and React 19.*

[![Latest Release](https://img.shields.io/github/v/release/hankyleisplay/AetherUninstallTool?color=0284c7&label=Release)](https://github.com/hankyleisplay/AetherUninstallTool/releases/latest)
[![CI](https://github.com/hankyleisplay/AetherUninstallTool/actions/workflows/ci.yml/badge.svg)](https://github.com/hankyleisplay/AetherUninstallTool/actions/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-047857.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-334155)
![Stack](https://img.shields.io/badge/Tauri%20v2-Rust%20%2B%20React%2019-0ea5e9)

[下載最新版本](#-下載安裝--download) · [核心亮點](#-核心亮點--highlights) · [跨平台支援](#-跨平台支援矩陣--platform-matrix) · [安全防護架構](#-安全防護架構--safety-architecture) · [本機開發](#-本機開發--development)

</div>

---

## 📸 介面預覽 / Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <strong>深色模式 · 繁體中文（Dark Mode · zh-TW）</strong><br /><br />
      <img src="docs/screenshots/preview-dark-zh.png" alt="Aether Uninstaller Dark Mode Traditional Chinese" />
    </td>
    <td align="center" width="50%">
      <strong>淺色模式 · English（Light Mode · EN）</strong><br /><br />
      <img src="docs/screenshots/preview-light-en.png" alt="Aether Uninstaller Light Mode English" />
    </td>
  </tr>
</table>

---

## ✨ 核心亮點 / Highlights

- **Raycast / Linear 現代感介面與果凍微互動（v0.4.0 Custom Controls & Jelly Physics）**  
  純黑底色（`#0a0a0c`）搭配紫→藍漸層（`#5e5ce6 → #0a84ff`）相對空間佔比橫條圖、兩欄式佈局與滑出式詳情面板、毛玻璃大搜尋框（`/` 快捷鍵與單一自訂清除 `×` 鈕）、紅色危險解除安裝鈕（`#e5484d`）與 `Inter` + `Noto Sans TC` 等寬數字排版；**全面移除原生瀏覽器 `<select>`、核取方塊、`<progress>` 與原生搜尋清除鈕**，改以自訂漸層勾選框、膠囊開關、浮動下拉選單與細緻捲軸呈現，且全站按鈕按下皆具**果凍回彈效果**（自動尊重 `prefers-reduced-motion`）。
- **獨立「測試沙盒（Demo 樣本）」與自身排除（Isolated Sandbox & Self-Exclusion）**  
  新增獨立側邊欄選單「測試沙盒」，一鍵建立／清除僅位於使用者目錄（`HKCU` / `AppData` / `~/.local`）的安全模擬樣本（含正常解除安裝與失效路徑），絕不與真實軟體混雜；並於 Windows / macOS / Linux 全平台自動排除 `Aether Uninstaller` 本身，防止誤刪執行中的主程式。
- **修復 Windows 強制移除與單一 UAC 提權批次清理（Resilient Force Remove & Single-UAC）**  
  修正登錄檔守衛誤擋 `HKLM\SOFTWARE\[WOW6432Node\]Microsoft\Windows\CurrentVersion\Uninstall\<App>` 葉節點的問題（仍嚴格保護 `\Uninstall` 父機碼與系統 Hive）、修復 `WOW6432Node` 路徑、消除重複刪除、`Appx` 改走 `Remove-AppxPackage`，並將需要權限的安裝目錄與 `HKLM` 機碼合併為**單次 UAC 提權視窗**批次清除，完整回報任何失敗原因。
- **精準原生圖示與無資料夾圖示降級（Native App Icons & Brand Monograms）**  
  Win32 / MSI 自動探測主執行檔（含 `bin/`、`Application/`、`jdk/bin/` 如 Eclipse Temurin、`chrome.exe` 等）與 `.ico` 資產；Store / Appx 直接解析 `AppxManifest.xml` MRT 縮放圖示；絕不顯示黃色資料夾圖示，無法擷取時降級為依名稱雜湊配色的圓角品牌字母方塊。
- **智慧系統元件過濾與極速非同步掃描（Smart Filtering & Async Scanning）**  
  預設隱藏 `C:\Windows\SystemApps`、Framework、NonRemovable、無可讀 DisplayName 及 GUID 命名套件；列表副標題僅顯示「來源 · 版本」，發行商與 GUID 收納於詳情面板。Windows 併發執行登錄檔與 Appx 掃描（`CREATE_NO_WINDOW` + UTF-8），所有 I/O 皆透過 `spawn_blocking` 非同步執行。
- **深度殘留掃描與全方位安全防護（Safety-First Design）**  
  - 停用詞與套件識別碼精準比對，標記 **安全（Safe）**、**注意（Caution）**、**高風險（High Risk）**。
  - 嚴格路徑與登錄檔機碼守衛，阻擋系統根目錄、`$HOME`、`.config`、`Library`、`..` 穿越攻擊與 `\Uninstall` 容器本身。
  - **回收筒優先（Trash-first）**：預設移至系統資源回收筒／垃圾桶，移動失敗時明確報錯。
  - **本機備份快照與還原**：刪除前自動建立快照（單一快取上限 100 MB；單檔鎖定自動降級為中繼資料紀錄避免中斷清理），Windows 同步支援 `reg export` / `reg import`。
  - **模擬執行模式（Dry-Run）**：先預覽所有動作與釋放空間，不更動磁碟內容。
- **內建自動更新與零卡頓雙語（SHA-256 Auto-Updater & Instant i18n）**  
  透過 GitHub Releases API 檢查最新版本，下載時強制驗證 **SHA-256 校驗碼**並啟動原生安裝程式；**繁體中文／English** 與 **跟隨系統／淺色／深色** 即時切換不重掃應用程式清單。

---

## 💻 跨平台支援矩陣 / Platform Matrix

| 平台 | 支援套件與來源 | 圖示擷取 | 深度殘留與系統項目清理 | 備份與還原 |
| :--- | :--- | :--- | :--- | :--- |
| **Windows** | Win32 (64/32-bit)、MSI、Microsoft Store / Appx | `DisplayIcon` / 智慧主 `.exe` 探測（含 `bin/`）/ `AppxManifest.xml` MRT Logo / 雜湊品牌字母方塊 | `APPDATA`、`LOCALAPPDATA`、`PROGRAMDATA`、`Program Files`、登錄檔機碼、UAC 提權與強制移除救援 | 檔案快照 + `reg export` / `reg import` |
| **macOS** | `.app` Bundle、Homebrew Cask | `Contents/Resources/*.icns` 解碼（`icns`） | `Application Support`、`Caches`、`Preferences`、`Logs`、`Containers`、`LaunchAgents` | 檔案與設定檔快照還原 |
| **Linux** | Flatpak、Snap、APT/DEB、`.desktop`、`AppImage` | Freedesktop `hicolor` / `pixmaps` PNG & SVG | `~/.config`、`~/.cache`、`~/.local/share`、`~/.local/state`、`~/.var/app` | 檔案與啟動檔快照還原 |

---

## 🛡 安全防護架構 / Safety Architecture

```mermaid
flowchart LR
    A["選擇移除 / 清理項目"] --> B{"乾跑模式 Dry-Run?"}
    B -- "是" --> C["僅模擬並寫入操作日誌"]
    B -- "否" --> D["路徑與登錄檔機碼安全驗證"]
    D -- "受保護路徑" --> E["立即阻擋並回報錯誤"]
    D -- "通過驗證" --> F["建立本機備份快照 (manifest.json)"]
    F --> G{"回收筒優先 Trash-first?"}
    G -- "是" --> H["移至系統資源回收筒 / 垃圾桶"]
    G -- "否" --> I["直接移除"]
    H --> J["寫入 JSONL 操作日誌"]
    I --> J
```

---

## 📥 下載安裝 / Download

前往 **[Releases 最新版本頁面](https://github.com/hankyleisplay/AetherUninstallTool/releases/latest)** 下載對應作業系統的安裝檔：

| 作業系統 | 推薦格式 | 備用格式 |
| :--- | :--- | :--- |
| **Windows (x64)** | `*-setup.exe`（NSIS 安裝程式） | `*.msi` |
| **macOS (Apple Silicon & Intel)** | `*_universal.dmg` | — |
| **Linux (x86_64)** | `*.AppImage` | `*.deb` / `*.rpm` |

> **未簽章應用程式首次開啟提示 / First-Launch Notes**
> - **Windows**：若出現 SmartScreen 警示，點選「**其他資訊**」→「**仍要執行**」。
> - **macOS**：首次開啟若遭 Gatekeeper 攔截，請至「**系統設定 → 隱私權與安全性**」允許開啟，或執行：
>   ```bash
>   xattr -cr "/Applications/Aether Uninstaller.app"
>   ```
> - **Linux**：使用 AppImage 前請先賦予執行權限：
>   ```bash
>   chmod +x Aether.Uninstaller_*_amd64.AppImage
>   ```
> - 建議初次測試時先於「**偏好設定**」開啟「**模擬執行模式（Dry-Run）**」。

---

## 🛠 本機開發 / Development

### 前置需求 / Prerequisites

- **Node.js 22+** 與 **pnpm**
- **Rust 1.92+**（stable toolchain）
- **Linux 系統相依套件**（Ubuntu / Debian）：
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev
  ```

### 常用指令 / Commands

```bash
# 安裝前端相依套件
pnpm install

# 執行前端單元測試（Vitest）
pnpm test

# 型別檢查與建置前端
pnpm build

# 啟動純瀏覽器預覽（使用模擬資料與向量圖示）
pnpm dev

# 啟動 Tauri 原生桌面應用程式
pnpm tauri dev

# 執行 Rust 後端單元測試與 Clippy
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# 打包原生發布安裝檔
pnpm tauri build
```

---

## 📄 授權條款 / License

本專案採用 [GNU General Public License v3.0 (GPL-3.0)](LICENSE) 開源授權。
