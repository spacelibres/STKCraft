# 2026-11-08 — M10 验收（自动化/UI/发布）

- **MCP：** stkcraft-cli mcp（stdio JSON-RPC 2.0）：initialize/tools/list/tools/call，9 工具，错误码/8 MiB 上限/stdout 仅协议；CLI 23 测试。
- **UI：** Ctrl+K 命令面板、zh-Hans/en 字符串、About（版本/commit/build/命令数）、统一状态栏；UI 20 测试。
- **发布：** packaging/package-windows.ps1 与 package-linux.sh（无签名、无上传、dry-run 通过、注入 SHA/date）；docs/releasing 更新。
- **门：** cargo xtask ci 通过。
- **边界：** 未做安装器/签名（需发布决策）、i18n 未覆盖动态内容。
