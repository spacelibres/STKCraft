> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** V0.1.0

# 外部资源加载

天体贴图是可执行文件旁的独立文件。原生程序先查找运行时环境变量 `STKCRAFT_ASSETS_DIR` 指向目录下的 `textures/`；未设置时查找程序旁的 `assets/textures/`、macOS 应用资源目录，或开发目录中的 `crates/render/assets/textures/`。显式指定的目录无效时报告错误，不静默改用其他目录。程序不自动下载资源。

Windows 和 Linux 本地打包脚本把贴图和 `ATTRIBUTION.md` 放进资源包，贴图不会编进程序。应保留 `assets/textures/` 与可执行文件的相对位置。资源名称限定为项目清单，单张图片最大 16 MiB，尺寸最大 4096×4096；缺失或无效的资源会报告。没有可信表面贴图或缺少姿态模型的天体使用纯色球体表示，并提示资源或姿态不可用；不绘制无法确定方向的表面图和经纬网。现有部分小卫星贴图是示意性的程序生成图，不代表观测数据，来源见 `ATTRIBUTION.md`。

界面图标与信天翁标志分别从资源根目录的 `icons/` 和 `brand/albatross.png` 加载，原生窗口与欢迎页使用同一原图。Windows 和 Linux 包含这些独立文件与许可说明；可通过 `STKCRAFT_ASSETS_DIR` 指定完整资源根目录。Web 从同源目录异步加载。

浏览器部署从同源 `assets/textures/` 异步读取贴图。用户自有银河图位于资源根目录的 `user/milky_way.png`，例如项目内或程序旁的 `assets/user/milky_way.png`；浏览器部署也使用同源 `assets/user/milky_way.png`。该图来源与 SPDX 许可尚未确认，项目不会自动打包或再分发。浏览器实际加载流程尚待运行验证。

原生运行时可设置 `CRAFT_FONTS_DIR` 指向 craft-fonts 仓库根目录，按 manifest 外部读取字体；未设置或读取失败时回退系统字体。此目录不参与编译或打包。Web 暂不加载外部 craft-fonts；界面框架保留基础内置字体。字体与许可细节见 [字体与统一格式](typography-and-style.md)。

## 修订历史

- 2026-11-09：建立外部资源路径及约束。
