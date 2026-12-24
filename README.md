# DNS Jumper

DNS Jumper 是一款面向 Windows 的原生 Rust 桌面 DNS 管理工具，界面使用简体中文并采用紧凑表单布局。它使用 Iced 原生窗口与软件渲染器，不依赖 WebView 或 JavaScript 运行时。

## 功能

- 枚举当前启用的网络适配器并显示系统正在使用的 DNS 地址。
- 一键切换 Cloudflare、Google DNS、Quad9 与 AdGuard DNS。
- 对 IPv4 和 IPv6 DNS 地址分别执行 UDP DNS 查询并比较响应时间。
- 对全部预设并行测速，并自动选用响应最快的 DNS 服务。
- 输入自定义 IPv4 或 IPv6 DNS 地址。
- 将 DNS 恢复为 Windows 自动获取设置。
- 通过 Windows 原生网络 API 修改 DNS，不调用 PowerShell 或 `netsh`。

DNS 设置需要管理员权限。程序清单会在启动时请求 UAC 提权。Windows DNS 设置 API 要求 Windows 10 版本 2004（内部版本 19041）或更高版本。

## 开发

环境要求：Rust stable、Windows 10 版本 2004 或更高版本。首次构建会下载 Cargo 依赖。

```powershell
cargo run
cargo build --release
cargo fmt --all -- --check
cargo clippy --release -- -D warnings
```

发布构建会启用薄 LTO、单代码生成单元和符号裁剪，以减少可执行文件体积。GUI 使用 Iced 的 tiny-skia 软件渲染器，避免引入 GPU 后端及其额外运行时。

## 目录

```text
.
├── .github/workflows/windows.yml   # Windows CI 与安装包发布
├── installer/dnsjumper.nsi         # NSIS 安装程序脚本
├── resources/                      # Windows 程序清单和资源定义
├── src/app.rs                      # Iced 桌面界面与交互状态
├── src/dns/                        # DNS 预设、校验和延迟探测
├── src/platform/windows.rs         # Windows 网卡枚举和 DNS 修改
├── src/main.rs                     # 程序入口
├── Cargo.toml
└── Cargo.lock
```

## Windows 安装包

推送到 `main` / `master` 或手动运行 GitHub Actions 会构建并上传 Windows x64 安装包。推送 `v*.*.*` 标签会同时创建 GitHub Release 并附加安装程序。

安装包默认输出到 `target/release/DNS-Jumper-<version>-Setup.exe`。
