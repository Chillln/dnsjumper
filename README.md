# DNS Jumper

DNS Jumper 是一款面向 Windows 的轻量原生 Rust DNS 管理工具，界面参考经典 DNS Jumper：左侧操作按钮，右侧选择网卡与 DNS。直接使用 Win32 标准控件（仅依赖 `windows-sys`），无 GUI 框架、无 WebView，单文件体积极小。

## 功能

- 枚举已连接网卡，可选择单个网卡或“所有网络适配器”。
- 内置常用 DNS；点击“DNS 列表…”可增加、修改、删除、排序（IPv4 / IPv6 均可）。绿色免安装版默认保存在程序同目录 `dnsjumper.ini`，安装版保存在 `%APPDATA%\DNSJumper\dnsjumper.ini`。
- “最快 DNS”并行测速全部预设并自动选中最快的一项。
- 自定义 IPv4 / IPv6 DNS，并可分别检查两个地址的解析时间。
- “清除 DNS”恢复自动获取，应用或清除后自动刷新系统 DNS 解析缓存。
- 通过 Windows 原生 API 修改 DNS，不调用 PowerShell 或 `netsh`。

DNS 设置需要管理员权限。程序清单会在启动时请求 UAC 提权。Windows DNS 设置 API 要求 Windows 10 版本 2004（内部版本 19041）或更高版本。

## 开发

环境要求：Rust stable、Windows 10 版本 2004 或更高版本。首次构建会下载 Cargo 依赖。

```powershell
cargo run
cargo build --release
cargo test --release
cargo fmt --all -- --check
cargo clippy --release -- -D warnings
```

发布构建启用 LTO、`opt-level = "s"` 与符号裁剪以缩小体积。

## 目录

```text
.
├── .github/workflows/windows.yml   # Windows CI 与安装包发布
├── installer/dnsjumper.nsi         # NSIS 安装程序脚本
├── resources/                      # 图标 (ico)、清单与资源定义
├── src/app.rs                      # Win32 主窗口
├── src/settings.rs                 # DNS 列表管理窗口
├── src/store.rs                    # DNS 列表持久化
├── src/dns/                        # DNS 预设、校验和延迟探测
├── src/platform/windows.rs         # Windows 网卡枚举和 DNS 修改
├── src/main.rs                     # 程序入口
├── Cargo.toml
└── Cargo.lock
```

## Windows 发布包

推送到 `main` / `master` 或手动运行 GitHub Actions 会同时构建并上传绿色免安装版与安装版。推送 `v*.*.*` 标签会创建 GitHub Release 并附带两个版本：

- **绿色免安装版**：`target/release/DNS-Jumper-<version>-Portable.zip`（解压后单文件 `dnsjumper.exe` 直接运行，配置随目录保存在 `dnsjumper.ini`）
- **安装版**：`target/release/DNS-Jumper-<version>-Setup.exe`（NSIS 安装程序）
