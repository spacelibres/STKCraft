# 本机安装的 Ansys STK 能力盘点

> 状态：**初版（黑盒清单，待运行时核实）**
> 盘点机器：本机（Windows x64）
> 盘点日期：2026-11-10
> 对标口径参考：[target-app-parity.md](target-app-parity.md)（其基线为 STK 13.1.0，本机为 11.6.0，见下文差异说明）

## 摘要

本机安装的是 **STK 11.6.0 x64**（注册表 `DisplayVersion = 11.6.0`，`DisplayName = "STK 11 x64"`），
安装根目录 `C:\Program Files\AGI\STK 11\`，另有 `STK Analyzer`、`SEET`、`STK Parallel Computing`、
`STK Engine 资源`、`DSIM`、多个数据/连接插件以及 MATLAB / Model Center 连接器。

**注意**：这不是 [target-app-parity.md](target-app-parity.md) 对标的 13.1.0（Ansys 2026 R1）。
11.x 属于更早的版本线（Ansys 收购前，打包模型仍以"基础产品 + 插件/附加项"为主，尚无 12.3 起的
Pro/Premium/Enterprise 三档）。做数值对照时，版本差异要写进采样记录，不能直接等同 13.1.0。

## 净室声明（怎么盘点的、没做什么）

本报告只用了两类证据，均符合净室黑盒边界：

1. **目录与文件名的枚举**（`ls` 顶层目录与关键子目录，未打开任何文件）。
2. **Windows 注册表元数据**（已安装组件名、版本值、安装路径；未读取许可文件内容）。

**没有做**（这些是红线，不在本报告范围内）：

- 没有读取安装目录内任何文件的内容（`.xml`/`.htm`/`.dat`/`.lic`/`.bsp`/`.jar` 等一律只看文件名）。
- 没有反汇编或字符串提取任何二进制。
- 没有复制图标、纹理、星历、样例场景、帮助正文或许可文件。
- 没有提交任何 STK 生成的文件。

因此本报告每个条目都是 **"文件名/注册表层面的存在性证据"**，不等于 **"运行时已授权且可用"**。
"文档目录存在" ≠ "功能已购买/启用"。授权范围只能通过 STK 运行时（Help ▸ About / License Manager）
确认，或由 owner 核对许可（许可文件内容本身按规则不可读）。

## 安装事实

| 项 | 值 | 证据 |
|---|---|---|
| 产品名 | STK 11 x64 | `HKLM\SOFTWARE\AGI\STK\11.0` → `DisplayName` |
| 版本 | **11.6.0** | `DisplayVersion` |
| TETK 版本 | 1.0 | `TETKversion` |
| 安装根目录 | `C:\Program Files\AGI\STK 11\` | `InstallHome` |
| 二进制目录 | `C:\Program Files\AGI\STK 11\bin` | `STKBinaryFolder` |
| 许可目录 | `C:\Program Files (x86)\AGI\Licenses\` 与 `C:\Program Files\AGI\Licenses\` | `ProductLicenseFolder` / `ProductLicenseFolder64` |
| License Manager | 3.0.21 | `HKLM\SOFTWARE\WOW6432Node\AGI\LicenseManager` |

主图形界面可执行文件为 `bin\AgUiApplication.exe`（`bin\STK.lnk` 指向它）；`bin\Viewer.lnk` 指向 Viewer。
`Modules` 目录为空，模块授权不在该目录体现（授权以许可文件 + 运行时 Product 页为准）。

## 已安装组件 / 插件（注册表枚举）

| 组件 | 说明 |
|---|---|
| STK 11（核心） | 场景、对象模型、传播、访问、图形、报告 |
| STK Analyzer 11 x64 | 参数研究 / 权衡研究 / DOE（Model Center 集成） |
| STK Space Environment and Effects Tool (SEET) 11 x64 | 空间环境与效应 |
| STK Parallel Computing 11 | 并行计算 |
| STK Engine Deployment Resources 11 x64 | 无 UI 引擎部署资源 |
| STK Distributed Simulation (DSIM) 11 | DIS / HLA 分布式仿真 |
| STK Planetary Data Supplement 11 x64 | 行星数据补充 |
| STK Local Help System 11 x64 | 本地帮助 |
| STK ArcGIS REST Plugin 11 | ArcGIS 底图/服务 |
| STK CZML Exporter Plugin 11 x64 | Cesium CZML 导出 |
| STK Navigation Files Plugin 11 x64 | 导航文件（GPS/星历等） |
| STK Spectrum Analyzer Plugin 11 x64 | 频谱分析 |
| STK Web Map Service Plugin 11 x64 | WMS 底图 |
| STK Model Center Plug-in 11（WOW64） | Model Center 连接（配合 Analyzer） |
| Matlab Connector | `HKLM\SOFTWARE\AGI\Matlab` |
| RT3 | `HKLM\SOFTWARE\AGI\RT3`（3D 场景/可视化） |

## 顶层目录结构（仅名称）

`bin`、`Connect`、`Data`、`Help`、`Modules`、`Plugins`、`Prefs`、`SpEnv`、`STKData`、
`STKAnalyzer`、`STK_Engine_Resources x64`、`CodeSamples`、`Agreements`。

## 能力清单（按领域）

> 每项后括号内为**证据文件名/目录名**，置信度均为"名称级存在"，未做运行时验证。

### 1. 对象模型（`Help/Content/stk/ObjectMap_*.htm`）

Scenario、Planet、Star、Satellite、Aircraft、GroundVehicle、Ship、Missile、Rocket、
GreatArc Vehicle、Facility、Target、AreaTarget、LineTarget、Place、Sensor、Radar、
Receiver、Transmitter（Xmtr）、Antenna、CommSys、Constellation、Chain、CoverageDefinition、
CoverageFOM、AttitudeCoverage、AttitudeCoverageFOM、Volumetric、MTO（多轨迹对象）、AdCAT、Calendar（cat）。

### 2. 传播器（`vehSat_orbitProp_*.htm` + `bin/*.dll`）

- TwoBody（含 J2、J4）；J2Perturbation；11Param。
- HPOP（高精度轨道传播，`AgVeHPOP.dll`）；LOP（长期轨道预测，`vehSat_orbitProp_LOP.htm`）。
- SGP4/SDP4 系列：`AgAsCssiSGP4.dll`、`AgAsAFSPCSGP4.dll`、`AgAsAFSPCSGP4_V7.dll`、
  `AgAsAFSPCSP_5_4_1/5_4_2.dll`、`AgAsAFSPCSP_V7.dll`、`AgAsUserExtSGP4.dll`（用户自定义 SGP4）。
- GPS（广播星历，`AgAsGPS.dll`）、SP3（精密星历）、SPICE 星历（`AgAsSpkEphem.dll`）、
  JPL DE（`AgAsJPLDE.dll`）、实时/外部星历、GreatArc、Ballistic（Rocket）、SimpleAscent（Rocket）。

### 3. 坐标类型与参考系（`vehSat_coordType_*.htm`、`referenceframes*.htm`）

- 坐标类型：Cartesian、Classical、DelaunayVariable、Equinoctial、Geodetic、MixedSpherical、
  Spherical、TargetAsymptote。
- 参考系：中心天体参考系、车辆参考系、传感器指向、VGT（向量几何工具，`AgVGT.dll`）、
  CRDN 坐标/姿态框架（`AgCrdn.dll`）。
- 岁差/章动数据（`STKData/ICRF/`）：IAU2000A（7 个 `.dat/.bdat`）与 IAU2006（6 个 `.dat/.bdat`）序列。

### 4. 访问 / 覆盖 / 链 / 星座

- Access（`accessComponents.html`、`AgAt.dll`）、Coverage（`AgCov.dll`）、Chains（`AgChain.dll`）、
  Constellation（`AgUiConstellationPages.dll`）、CommSys 与 Deck Access（`DeckAccessAdv.htm`）、
  共位分析（`AgUtCollocationCore.dll`）。

### 5. 传感器 / 射频 / 雷达 / EOIR

- Sensor（`AgSensor.dll`）、Radar（`AgSTKRadar.dll`）、Receiver/Transmitter/Antenna（`AgSTKAntenna.dll`）、
  电波传播（`AgSTKEMPropagation.dll`）、通信系统（`AgSTKComm*.dll`）、频谱分析插件、EOIR（`AgUiEOIRPages.dll`）。

### 6. 姿态（`attitude`、`AttitudeCoverage`）

姿态文件、力矩、姿态覆盖对象、`AgAttSim.dll`。

### 7. 空间环境（SEET）

`AgStkSpEnv.dll`、`AgStkSpEnvGfx.dll`、`SpEnv/ModelDatabases`。

### 8. Astrogator（`AgGator.dll`、`AgStkGator.dll`、`AgUiGDE.dll`）

`STKData/Astrogator/` 下有 `Calculation_Objects`、`Propagators`、`MCS_Segments`、`Stopping_Conditions`；
`Plugins/` 下有 `Astrogator Script Driver.xml`、`AstrogatorOptimizer.xml`。

### 9. 优化 / 搜索 / 权衡研究

- 数值优化：IPOPT（`AgSearchIPOPT.dll`、`AgUtNumericalOptIPOPTAdapter.dll`）、
  SNOPT（`AgSearchSNOPT.dll`、`AgUtNumericalOptSNOPTAdapter.dll`）、二分搜索（`AgSearchBisection.dll`）。
- STK Analyzer：DOE / 权衡研究 / 参数扫描，Model Center 集成。

### 10. 调度 / SOLIS / RT3

`scheduler`、`solis` 帮助目录；`rt3` 帮助目录与 `AgRt3*.dll`、`RT3-Plugins.xml`。

### 11. 图形 / 地形 / GIS / 可视化

- 渲染：OpenGL（`AgGxRendererGL.dll`）、`AgGx*` 系列（场景、地形、影像、覆盖、标记）。
- 3D 格式：glTF（`AgGx3dGltf.dll`）、COLLADA（`AgGx3dColladaLoader.dll`）、3D Tiles（`AgUt3DTiles.dll`）。
- 地形：DTED（`AgAsDtedConvert.exe`）、PDTT、`AgGx3dTerrainCreate.exe`。
- 影像：分块影像（chunked）、BingMaps（`AgGxPI3dTerrainImageUserBingMaps.dll`）。
- GIS：GDAL（`AGI_gdal1101.dll`）、PROJ（`AGI_proj.dll`）、GeoTIFF（`AGI_geotiff.dll`）、
  KML（`AgUtKml.dll`）、Shapefile（`AgAsGisShpFile.dll`）、`ogr2ogr/ogrinfo/gdal_translate` 工具。
- 标记：MIL-STD-2525（`AgGxCreate2525Marker.exe`）、自定义标记。
- 视频：`AgGxVideo.dll` + FFmpeg 运行库（`avcodec/avformat/avutil`）。
- Visualization Objects（`STKData/VO/`）：`3DTilesets`、`Globes`、`Clouds`、`Markers`、`Models`、
  `Textures`、`stars.mag.data`（星等数据）。

### 12. 数据（`STKData/`，仅名称）

- **中心天体（31 个）**（`CentralBodies/`）：Sun、Mercury、Venus、Earth、Moon、Mars、Phobos、Deimos、
  Jupiter、Io、Europa、Ganymede、Callisto、Saturn、Titan、Rhea、Dione、Tethys、Enceladus、Iapetus、
  Hyperion、Mimas、Phoebe、Uranus、Titania、Neptune、Triton、Pluto、Charon、Ceres、Ariel。
- **SPICE 内核**（`Spice/`）：`planets.bsp`、`ceres/jupiter/mars/neptune/pluto/saturn/uranus.bsp`（另 `ReadMe`）。
- **IAU 岁差/章动**（`ICRF/`）：IAU2000A 与 IAU2006 的 `X/Y/S/XYS(.dat/.bdat)` 序列。
- **通信模型**（`Comm/SrcModFiles`）；**Astrogator**（见上）；**VO**（见上）。

### 13. 自动化 / 编程接口

| 接口 | 证据 |
|---|---|
| Connect（TCP 命令通道） | `CONNECT.exe`、`ConnectConsole.exe`、`AgConnect.dll`、`Connect/Includes/AgConnect.h`（C API）、Java、PERL（`Stk.pm`） |
| COM / STK X（ActiveX） | `STKX.dll`、`STKXNewUser.exe`、`STKXTest.exe`、`AgSTKX*.dll` |
| Java API | `agi.stk*.jar`（core/objects/astrogator/graphics/ui/util/vgt/stkx）+ `AgJNI*.dll` |
| .NET | `Primary Interop Assemblies`、`AGI.Presentation.Controls.dll` |
| MATLAB | `mexConnect.mexw64`、`AgFlightMATLAB.dll`、`bin/Matlab/`、`AgMatlabAPI_Prefs.dll` |
| STK Engine（无 UI） | `AgSTKEngine.dll`、`AgSTKServerEngine.dll`、`AgStkBroker.dll`、`STK_Engine_Resources x64` |
| 脚本 | `AgScript*.dll`、`AgSlang.dll`（S/Lang） |
| 并行 | `AgStkParallel.dll` |
| DSIM | `AgRtDIS.dll`、`AgRtMakHLA13/1516/1516E.dll`、`vlDIS/vlHLA*.dll` |

## 与本地 STKCraft 计算的对照

本机的 STK 用于 owner-run 数值对照（见 [target-app-parity.md](target-app-parity.md#与-stk-数值对比owner-run-oracle)）。
对照时必须在记录里写清 STK 版本（本机 11.6.0，非 13.1.0）。可对照的能力 → 本地 crate 映射：

| STK 能力 | 本地实现 | 对照建议（合成场景 + CSV 导出） |
|---|---|---|
| 时间尺度 / 闰秒 | `crates/time` | TAI/UTC/GPS/TT/TDB 互转；2016-12-31 与 2027-05-19/20 边界 |
| 坐标 / 参考系 / VGT | `crates/frames` | ICRF↔ITRF、IAU2000A/2006 岁差章动、向量/角度计算 |
| 传播器 TwoBody/J2/J4 | `crates/astro` | 位置/速度 7 天逐点对比（容差 target 见 parity 文档） |
| HPOP | `crates/astro`（HPOP） | 同样本 7 天，100 m/天 target（待实测） |
| SGP4 | `crates/astro`（SGP4） | Vallado 测试集 + 同 TLE 对照 |
| 星历 SPK/JPLDE/SP3 | `crates/ephem` | 同一内核/同一 SP3 的插值对比 |
| 访问 / 覆盖 / 链 | `crates/access` | 地面站-卫星访问窗口、事件时刻与持续期 |
| 报告 | `crates/report` | 同字段输出值对比 |
| CCSDS / `.sc` 导入 | `crates/formats` | 格式解析结果 vs STK 对象重建 |
| Connect / 控制通道 | `crates/automation`、`crates/engine` | 程序化调用不弹对话框、三通道行为一致 |

**容差先写后测**（parity 文档口径）：TwoBody < 1e-9 km/天；J2 < 1e-6；SGP4 对参考实现 < 1e-6 km；
HPOP 对 STK < 100 m/天（target，待实测）。未跑 owner oracle 前，任何"与 STK 数值一致"的表述都不成立。

## 待核实项

1. **授权模块**：哪些模块已授权只能经运行时 Product 页 / License Manager 确认（许可文件内容不可读）。
2. **菜单目录**：540 条命令目录的实测（M0 里程碑起的"菜单目录 oracle"流程）尚未执行，本报告不含菜单级目录。
3. **数值**：所有数值对照仍是 `unverified`，须 owner-run oracle 后改为 `measured`（含样本量与容差）。
4. **精确发布信息**：11.6.0 的发布日期/对应 Ansys R 版本未核实（11.x 属 Ansys 收购前的版本线）。

## Revision history

- 2026-11-10 — 初版：基于目录/文件名枚举与注册表元数据的黑盒能力盘点；未读取任何安装文件内容；未做运行时验证。
