<div align="center">
  <img src="assets/AppIcon.svg" width="84" height="84" alt="CollectionDown" />

  <h1>CollectionDown</h1>

  <h3>哔哩哔哩收藏集 / 个性装扮下载工具</h3>

  <p>纯 Rust 实现 WinUI 3 风格</p>

  <p>
    <a href="https://github.com/Liu233c/CollectionDown/releases"><img src="https://img.shields.io/github/v/release/Liu233c/CollectionDown?style=flat" alt="Release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078D4?style=flat" alt="Platform" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg?style=flat" alt="MIT License" /></a>
  </p>

  <br/>
  <img src="docs/images/screenshot.png" width="820" alt="CollectionDown 界面预览" />
</div>

## 功能特性

- **原画与动态视频下载**：支持解析哔哩哔哩数字收藏集（典藏卡、集齐奖励、封面图）与个性装扮（空间头图、主页背景、表情包），一键下载高清原图与对应 MP4 视频。
- **多种导入方式**：
  - 内置站内搜索（支持按「全部 / 收藏集 / 装扮」筛选、最近搜索与分页加载）。
  - 直接粘贴链接、`b23.tv` 短链或 `act_id` / `item_id`。
  - 选择分享二维码图片、**直接拖入窗口**或 **`Ctrl+V` 粘贴剪贴板截图/链接**自动识别。
- **高效并发下载**：可配置并发任务数（1–8），支持实时速度/进度条显示、取消与单任务失败重试、文件名非法字符清洗、重名自动去重及按名称自动创建子文件夹。
- **原生轻量体验**：
  - 无外部运行时依赖，单文件体积约 **1.8 MB**。
  - Windows 11 系统 Mica 材质、深色/浅色/跟随系统主题切换、Per-Monitor DPI V2 适配。
  - 基于 `DwmFlush` 的显示器原生刷新率动效（空闲时零占用），支持筛选重排、悬停反馈与大图 Lightbox 预览。

## 使用方法

1. 前往 [Releases](https://github.com/Liu233c/CollectionDown/releases) 下载最新版 `collection-down.exe` 并运行（推荐 Windows 10 / 11 x64）。
2. 通过「搜索」查找目标，或粘贴链接 / 拖入分享二维码截图后点击「解析」。
3. 勾选需要保存的图片或视频，选择保存目录，点击「下载」。

## 从源码构建

### 环境要求

- Windows 10 / 11 x64
- Rust 工具链（`stable`，`x86_64-pc-windows-msvc`）
- Windows SDK（提供 `rc.exe` 用于编译图标与清单资源）

### 构建命令

```powershell
cargo build --release --locked
```

构建产物位于 `target/release/collection-down.exe`。

## 许可证

本项目基于 [MIT License](LICENSE) 开源。
