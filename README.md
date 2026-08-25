# SysMon

輕量級 Windows 系統監控工具，具備網路流量追蹤、背景服務模式與系統匣整合。

![Version](https://img.shields.io/badge/version-0.5.0-blue) ![Platform](https://img.shields.io/badge/platform-Windows-lightgrey) ![License](https://img.shields.io/badge/license-MIT-green)

## 功能特色

### 核心監控
- **CPU**：即時整體 + 各核心使用率（背景執行緒取樣，不阻塞 UI）
- **記憶體**：RAM 使用量與總量
- **GPU**：NVIDIA GPU 使用率與 VRAM（透過 nvidia-smi，背景查詢 + 快取）
- **網路**：即時上下載速度圖表（60 秒歷史）、每日/每月流量統計

### 流量管理
- 每日 / 每月流量上限設定
- 閾值警示通知（可自訂警告 % 與危險 %）
- 達到 100% 自動斷網（可選），並提供一鍵重新連接
- SQLite 持久化儲存，7 天流量歷史圖表
- 自動清理過期資料（預設保留 90 天）

### 架構亮點 (v0.5)
| 特性 | 說明 |
|------|------|
| 🚀 **零阻塞 UI** | 所有監控/DB/GPU 子程序呼叫都在背景執行緒；UI 只讀取快照 |
| 🔧 **Windows 服務模式** | `sysmon.exe --service` 以 SCM 服務常駐背景，開機自動啟動 |
| 📡 **Named Pipe IPC** | GUI 自動偵測服務：有服務 → 連線取得資料；無服務 → 本機模式 |
| 📌 **系統匣整合** | 最小化到匣、關閉視窗自動縮進匣、右鍵選單（顯示/隱藏/離開）|
| 🛠️ **服務管理 UI** | 設定頁可直接安裝/啟動/停止/解除服務 |

### 其他
- 繁體中文 / English 雙語介面
- 深色 / 淺色主題
- 單一執行個體保護
- TOML 設定檔（首次執行自動產生）
- 結構化日誌（tracing）

## 安裝

### 方式一：NSIS 安裝器（建議）
1. 下載 `SysMon-Setup-x.x.x.exe`
2. 執行安裝器，勾選「**Background Service**」即可安裝為背景服務
3. 完成後可選擇立即啟動

### 方式二：手動安裝服務
以系統管理員執行：
```bat
installer\service_install.bat
```
移除服務：
```bat
installer\service_uninstall.bat
```

### 完整移除
```bat
installer\uninstall.bat
```

## 建置

需求：Rust 1.75+（MSVC toolchain）

```bash
cargo build --release
# 產出: target\x86_64-pc-windows-msvc\release\sysmon.exe
```

NSIS 安裝器（需安裝 [NSIS](https://nsis.sourceforge.io/)）：
```bash
makensis installer\installer.nsi
```

## 測試

```bash
cargo test   # 12 個單元測試：alerts / config / ipc / formatting
```

## 架構

```
┌────────────────────────────────────────────────┐
│                UI Thread (egui)                │
│   只讀取 Arc<RwLock<MonitorData>> 快照 — 零阻塞 │
│   系統匣事件 / 主題切換 / 分頁渲染              │
├────────────────────────────────────────────────┤
│           sysmon-monitor thread (1s)           │
│   CPU / Memory / GPU(nvidia-smi) / Network     │
│   流量速率計算 / 警示閾值檢查 / 斷網控制        │
├────────────────────────────────────────────────┤
│             sysmon-db thread                   │
│   SQLite 寫入(60s) / 查詢 / 清理(每小時)        │
├────────────────────────────────────────────────┤
│         sysmon-ipc thread (僅服務模式)          │
│   Named Pipe \\.\pipe\sysmon_ipc 供 GUI 讀取    │
├────────────────────────────────────────────────┤
│              Windows Service (SCM)             │
│   StartPending → Running → StopPending         │
└────────────────────────────────────────────────┘
```

## 設定檔

位置：`%LOCALAPPDATA%\SysMon\config.toml`（與 exe 同目錄）

```toml
[network]
daily_limit_gb = 5.0      # 每日上限
monthly_limit_gb = 100.0  # 每月上限
warning_threshold = 0.8   # 警告閾值 80%
critical_threshold = 0.95 # 危險閾值 95%

[general]
start_minimized = true    # 啟動時最小化到匣
minimize_to_tray = true   # 關閉視窗 → 縮進匣

[monitoring]
data_retention_days = 90  # 資料保留天數
```

## 授權

MIT License
