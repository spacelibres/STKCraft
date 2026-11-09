> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** V0.1.0

# 外部资源加载

天体贴图是可执行文件旁的独立文件。原生程序先查找运行时环境变量 `STKCRAFT_ASSETS_DIR` 指向目录下的 `textures/`；未设置时查找程序旁的 `assets/textures/`、macOS 应用资源目录，或开发目录中的 `crates/render/assets/textures/`。显式指定的目录无效时报告错误，不静默改用其他目录。程序不自动下载资源。

Windows 和 Linux 本地打包脚本把贴图和 `ATTRIBUTION.md` 放进资源包，贴图不会编进程序。应保留 `assets/textures/` 与可执行文件的相对位置。资源名称限定为项目清单，单张图片最大 16 MiB，尺寸最大 4096×4096；缺失或无效的资源会报告。没有可信表面贴图或缺少姿态模型的天体使用纯色球体表示，并提示资源或姿态不可用；不绘制无法确定方向的表面图和经纬网。

界面图标与信天翁标志分别从资源根目录的 `icons/` 和 `brand/albatross.png` 加载，原生窗口与欢迎页使用同一原图。Windows 和 Linux 包含这些独立文件与许可说明；可通过 `STKCRAFT_ASSETS_DIR` 指定完整资源根目录。Web 从同源目录异步加载。

浏览器部署从同源 `assets/textures/` 异步读取贴图。用户自有银河图位于资源根目录的 `user/milky_way.png`，例如项目内或程序旁的 `assets/user/milky_way.png`；浏览器部署也使用同源 `assets/user/milky_way.png`。该图来源与 SPDX 许可尚未确认，项目不会自动打包或再分发。浏览器实际加载流程尚待运行验证。

原生运行时可设置 `CRAFT_FONTS_DIR` 指向 craft-fonts 仓库根目录，按 manifest 外部读取字体；未设置或读取失败时回退系统字体。此目录不参与编译或打包。Web 暂不加载外部 craft-fonts；界面框架保留基础内置字体。字体与许可细节见 [字体与统一格式](typography-and-style.md)。

## 修订历史

- 2026-11-09：建立外部资源路径及约束。

多语言目录以 `assets/i18n/<语言代码>.tsv` 外部加载：原生程序使用 `STKCRAFT_ASSETS_DIR` 或程序旁资源目录；开发构建可读取项目目录，Web 从同源路径异步读取。文件最多 1 MiB，必须是 UTF-8、合法且无重复键。目录缺失或损坏时界面提示并显示英文源键；变更在重启后读取。英文源键目前仍在代码中，尚未迁移到纯符号键。

NAIF 星历文件由外部内核目录加载，不编入可执行文件。当前本地 `kernels/naif/` 中的 DE440s、SAT441、JUP365、MAR099 经 [NASA 行星](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/planets/aa_checksums.txt)和 [卫星](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/satellites/aa_checksums.txt) MD5 清单核验一致，并另计算 SHA-256；覆盖、各类内核解析及自动管理仍须逐项验证。

核验记录（2026-11-09；本地文件哈希，MD5 与 NASA 清单一致）：

| File | NASA MD5 | Local SHA-256 |
|---|---|---|
| `de440s.bsp` | `3917ee56769db332790c751e2168843d` | `c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2` |
| `sat441.bsp` | `0d081d7e58504450cf2aa0b151a36b41` | `d7e444a9ba7a52b8f448ff0747030789524d2f0c1212e4e2bd7f5fc3c96444d5` |
| `jup365.bsp` | `9dcee11a333945310db8b76eb695fc9c` | `dbf016c01ba4d022154838000cf3f06962cf958ddc503a366f7fe8f81495c5cb` |
| `mar099.bsp` | `46f5740f86ec78b978ab96a82f0e42b7` | `9991e57b196bae1a096acc6e2afc6718102ee420d684695de0f0333064c046bc` |

按需运行 `pwsh -File packaging/get-naif-kernels.ps1 -Kernel de440s.bsp` 下载缺失文件；脚本只允许清单中五个固定 NASA 地址，限制下载字节数并核对固定 SHA-256。已有文件只核验，不覆盖；`-VerifyOnly` 只核验。原生界面从外部 `assets/naif/kernels.tsv` 读取文件清单，按焦点后台核验并加载；通过 `--kernels <目录>` 或 `STKCRAFT_KERNEL_DIR` 指定数据目录，未指定时查找工作目录或程序上级目录中的 `kernels/naif`。程序不会自动下载。托管文件按路径排序，手动加载的内核优先；文件缺失或哈希不符时提示，不提供伪造的数据。目录清单覆盖上表四种 SPK 和一个时间内核。

三维渲染 WGSL 位于外部 `assets/shaders/universe.wgsl`，与语言目录使用相同的原生资源根或 Web 同源路径；缺失、过大或无效时渲染报错。内核和着色器均不是作为二进制嵌入的资源。

2026-11-09 对照 [NAIF 的 gm_de440.tpc](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/gm_de440.tpc) 原始文件：本地 `kernels/naif/gm_de440.tpc` 的 SHA-256 为 `924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140`，与当时下载的文件一致。该文件包含不同来源的参数，不能把每个条目都称为 DE440 测量。绑定宿主 GM 时必须填写相应 NAIF 编号、文件路径和预期 SHA-256；摘要核对文件内容，不能单独证明来源机构。

CLI 的 `kernel --load` 支持按顺序重复传入 `spk:<SHA-256>:<路径>` 、`text:<SHA-256>:<路径>` 或 `file:<路径>`；SPK 和 LSK 分别必须使用前两种形式，内容类型按文件头检查。元内核只作为清单读取，子文件需要分别指定并加载。CLI 与图形界面是独立会话；图形界面可输入路径和预期 SHA-256，在后台核验后提交，内核集合中途改变时明确提示重试。结果显示该次请求的路径和摘要，路径之后仍可能改变。目录清单中的托管内核仍按需后台加载。

2026-11-10 从 [NAIF naif0012.tls](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/lsk/naif0012.tls) 取得的文件 SHA-256 为 `678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b`，与本地文件一致。它由外部目录加载，校验摘要、完整参数与闰秒政策；缺失或不匹配时 SPK 时间换算不可用。摘要只证明文件一致性，不能单独证明发布者身份。`packaging/get-naif-kernels.ps1` 支持用户主动下载此文件；应用不自动下载。
