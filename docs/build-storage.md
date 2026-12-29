# 构建空间管理

> **Last reviewed:** 2026-12-30 · **Last updated:** 2026-12-30 · **Change:** major · **Status:** implemented; platform size measurements are local, not release guarantees

Rust 的 `target` 包含依赖、测试程序、增量缓存和调试符号，不等于最终应用大小。开发和测试配置默认关闭增量编译和调试符号，以控制长期占用；重复编译可能较慢，堆栈符号也较少。发布构建保留 Cargo 默认优化：本机对比中，体积优化配置虽然更小，却使一项轨道计算样本明显变慢。项目保留 panic unwind，不能为缩小体积改为 abort，否则会破坏会话崩溃恢复。

## 本地只保留最近一次成功构建

桌面端运行 `cargo xtask build`，网页原始模块运行 `cargo xtask build --wasm`。两者分别在 `dist/local/latest` 下保留一个文件，桌面端为 `stkcraft`（Windows 为 `stkcraft.exe`），网页端为 `stkcraft_web.wasm`。桌面端验证版本，网页端检查模块文件头。资源打包、浏览器绑定生成和部署另行执行。

每次构建在输出旁创建独占目录，通过检查后才替换上一次的文件。编译或验证失败时保留上一份可用结果。两条返回路径都清理本轮临时目录。`ci`、`clippy`、`test` 和 `wasm` 检查结束时也清除临时产物。完整 CI 的各步骤在本轮内共用同一个目录。

同一时间只运行一轮检查。强制关机后若提示目录已存在，先确认关联进程已退出，再核对遗留文件。程序不会接管已有目录。直接运行 Cargo 和外层编译 xtask 的 Cargo 仍有自己的缓存。其他临时验证应指定独立的临时目标目录，结束后及时清理。

## Windows 本地可运行版本

使用 `pwsh -File packaging/build-local-windows.ps1` 构建；脚本读取工作区版本，将程序写入 `dist/local/stkcraft-<版本>/stkcraft-<版本>.exe`，在旁边放置独立资源并验证程序报告的版本。确认新程序可运行后，脚本只删除本流程管理的旧版本可执行文件，再清理 Cargo release 缓存；旧目录中的用户资源不会删除。旧程序正在运行或清理失败时会报错。设置了其他 `CARGO_TARGET_DIR` 时须先取消设置。直接运行 Cargo 的中间产物仍由 Cargo 命名，不是交付文件。

## 按需调试

在需要定位问题时，仅对当前命令打开调试信息；完成后恢复默认设置。PowerShell：

```powershell
$env:CARGO_PROFILE_DEV_DEBUG = '1'
cargo build -p stkcraft
Remove-Item Env:CARGO_PROFILE_DEV_DEBUG
```

macOS、Linux 或 FreeBSD shell：

```sh
CARGO_PROFILE_DEV_DEBUG=1 cargo build -p stkcraft
```

测试程序使用 `CARGO_PROFILE_TEST_DEBUG=1`。若确需增量编译，可单次设置 `CARGO_INCREMENTAL=1`；它会覆盖配置并重新增加缓存。变量说明见 [Cargo 环境变量](https://doc.rust-lang.org/cargo/reference/environment-variables.html)。

## 清理编译缓存

先确认没有编译在运行，并备份需要保留的构建输出。`cargo clean` 会删除对应目录中的可执行文件及其构建结果，下一次编译需要重建；不要将用户项目、内核或唯一副本放在 `target`。

```sh
cargo clean --profile dev --dry-run
cargo clean --profile dev
cargo clean --release --dry-run
cargo clean --release
```

单独的临时目标目录可用 `cargo clean --target-dir <目录> --dry-run` 查看，再清理；确认路径是可丢弃的 Cargo 目标目录，不要对项目根目录或用户数据目录使用该参数。本地 Windows 构建脚本会在验证后清理 release 缓存；其他构建按需要手动清理。跨平台二进制大小、构建时间和运行速度应分别实测，不由本配置保证。

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-30 | minor | 按目标保留一份已检查产物，构建和验证结束后清理临时目录 |
| 2026-11-09 | major | 记录空间受限构建配置、按需调试与 Cargo 清理方法 |
