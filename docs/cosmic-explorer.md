# 宇宙浏览器

默认入口是可逐层浏览的天体体系。左侧目录支持搜索，顶部面包屑返回上级，右侧显示主天体、数据状态与原始资料。单击画布中的对象查看详情，双击进入该对象的系统；拖动旋转，右键拖动平移，滚轮缩放。“拉近”查看行星本体，重置相机恢复系统尺度。

银河系、太阳系、八大行星及其天然卫星、系外恒星系统、人造飞船、人造卫星、彗星、柯伊伯带都有目录入口。银河系布局是示意，不是完整恒星巡天。系外系统包含 TRAPPIST-1、Proxima Centauri、51 Pegasi 与 HR 8799 的代表性条目；其中 TRAPPIST-1 的七颗行星与 HR 8799 的四颗行星都可单独选择。这不表示已经收录全部系外行星。

## 时间与任务

打开任务后使用任务时钟。空工作区使用明确标出的 2026-01-01 UTC 预览起点，播放及七天时间滑块驱动画面；浏览不会创建任务或改变任务中央天体。人造卫星来自打开的任务，也可明确点击“载入示例”。现有 TLE 传播器输出地心状态；任务中央天体为太阳或月球时，这些卫星的位置显示不可用，避免错误移动原点。

## 数据边界

| 内容 | 当前数据与限制 |
|---|---|
| 太阳系与天然卫星 | 复用现有天体目录。解析模型、近似圆轨道、SPK 状态分别标识；没有轨道数据的天然卫星保留目录入口，空间视图不伪造位置。 |
| SPK | 使用 TAI→TDB/J2000 ET 转换；子天体与主天体必须具有可匹配的精确原点，地心零点除外。缺少原点时显示不可用。 |
| 飞船 | Voyager 1、Voyager 2、New Horizons 使用 JPL Horizons 的日心几何 ICRF 位置样本，或当前加载的 SPK。 |
| 彗星 | 1P/Halley、67P/Churyumov–Gerasimenko、2P/Encke 使用相同来源与坐标约定。彗尾是示意符号。 |
| Horizons 样本 | 范围为 2026-01-01 至 2026-01-08 00:00 TDB，逐日采样，仅在范围内线性插值。插值精度为 `unverified`，范围外不外推；查询地址随条目保存。 |
| 系外系统 | 主星关系及轨道尺度有原始资料；相位、朝向、银河系布局和显示颜色是示意，不是预测星历。未给出的物理半径保持未指定。 |
| 柯伊伯带 | 约 30–50 AU 的有界程序化环带；粒子不是带有名称或测量轨迹的真实对象。 |

系统内距离使用线性 km 比例；小天体的可见标记会放大。画面布局或纹理不能作为已测量精度的证据。运行中的应用不会自动下载星表、星历或其他资料。

## 启动与导出

```sh
cargo run -p stkcraft -- --explore milky-way
cargo run -p stkcraft -- --explore jupiter --zoom 100
cargo run -p stkcraft -- --explore trappist-1-system
cargo run -p stkcraft -- --explore spacecraft
cargo run -p stkcraft -- --sample --explore artificial-satellites
cargo run -p stkcraft -- --explore kuiper-belt --screenshot kuiper-preview.png
```

`--explore` 同样用于原生窗口与软件 PNG 导出。UI 命令面板可搜索 `view.explore.<目录 id>`；仅改变显示位置，不打开程序化对话框或执行任务编辑。

## 原始资料

- [JPL Horizons API](https://ssd-api.jpl.nasa.gov/doc/horizons.html)：飞船与彗星样本；完整查询参数在代码数据与对象来源中。
- [NAIF SPK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html)：ET 原点和 SPK 语义。
- [NASA 系外行星目录](https://science.nasa.gov/exoplanets/exoplanet-catalog/)：主星关系和轨道尺度；每颗行星有独立条目链接。
- [JPL 卫星轨道参数](https://ssd.jpl.nasa.gov/sats/elem/)、[物理参数](https://ssd.jpl.nasa.gov/sats/phys_par/)；[NASA 柯伊伯带](https://science.nasa.gov/solar-system/kuiper-belt/)。

英文镜像为待人工审阅草稿；本文不是发布说明。
