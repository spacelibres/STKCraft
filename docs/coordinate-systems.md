# Coordinate systems

Status: F2 core, renderer/UI migration is a later task. This document is the source of truth for
the body hierarchy, global origins and body-fixed frames implemented in `crates/ephem/src/bodies.rs` and `crates/ephem/src/origin.rs`.

## Conventions

- Internal positions are ICRF, kilometres; velocities are km/s.
- Internal time is an exact `stkcraft_time::Epoch`: integer TAI nanoseconds since the 2000-01-01T00:00:00 UTC instant.
- Body identity is the NAIF integer id: `BodySpec::body_id`, `BodyId::catalog_body`, `BodyId::from_naif_id`
  and `BodyCatalog::by_naif_id` link the 164-row catalogue and the 32 typed bodies by NAIF id, never by
  display name. `BodyId::parent` is the one parent table used for owner chains; a test asserts it agrees
  with the catalogue `parent` for every typed body.
- `ObjectState.identity` 绑定场景实例、外部来源修订、对象、位置来源、属主、原点、精确 TAI 时刻、模型输入和 EOP。`resolve_for_body` 另检查坐标系和分量有限性。安装内核或改变 OEM 可用性后，旧样本失效。此校验能识别错配和失效。自定义求值器仍须对提供的数值负责。
- `body` 和 `parentBody` 指动力学属主，`centralBody` 仅为显示中心。即使视图以地球为中心，火星固连状态仍相对于火星。
- 地心 TLE 状态直接使用 SGP4、二体和 HPOP 给出的 TEME 速度。`frames::transform_state` 计算 Rv + (dR/dt)r。固定 r，仅对 TAI 时刻前后各 0.5 s 的旋转做差。由 ICRF 旋转 OEM 状态时也使用该规则，覆盖端点无须外推。J2、J4 保留 1 s 位置中心差分，以计入轨道面和角速率变化。见[数值核对范围](superpowers/plans/2026-12-21-mission-foundations.md)。
- 显示中心天体可以是 32 个类型化天体中的任意一个（`scenario::CentralBody` 与 `BodyId` 一一对应，项目文件中用目录 id，
  如 `titan`）；`body.set` 与 `scenario.set centralBody` 拒绝其他名称且不改场景。它只决定视图，不改变任何任务状态的属主。
- `object.state` 与其他入口一样拒绝 SPK 卫星及其上的传感器（所有坐标系，原因为任务状态服务的同一文本），对所有对象只接受
  `origin` 为 `geocentric`。原始内核状态由 `kernel.state` 给出（`target`、`center`、`et` 为 TDB 秒；速度按 TDB 时间率；
  `coordinateConvention: unverified`）。在实现坐标时间尺度感知的 SPK 任务状态之前保持如此。
- The display central body types convert through `BodyId`, not strings: `scenario::CentralBody` (Earth, Sun,
  Moon) has `body_id()` and the parser `CentralBody::parse`; the 32-variant `render::CentralBody` has the total
  mappings `typed_body()`, `from_body_id()` and `from_scenario()`.
  `render::CentralBody` 不再有自己的字符串表：显示名称取自 `BodyId::name()`，小写 id 按 NAIF 编号取自天体目录，
  `from_id` 经目录精确（区分大小写）解析，只接受这 32 个类型化天体；手写的只剩与 `BodyId` 的类型映射。
- Only the 32 typed bodies can be dynamical owners. `scenario::parse_owner_body` reports a catalogue body outside
  them (such as Phoebe) as unsupported, distinct from an unknown name: project files fail with
  `ScenarioError::UnsupportedOwner`, and command parameters fail with "<key>: <id> is in the catalogue but is not
  supported as a dynamical owner".
- 创建卫星、设施与目标（`object.create.satellite`/`facility`/`target`）必须显式给出属主（`body` 或 `parentBody`），
  不再默认地球，与项目文件必须含 `body` 的规则一致；缺少属主时报 "body: explicit dynamical owner required"，场景与撤销历史不变。
  DEBUG 跟踪 `engine::object_body_param` 只记录两个键是否出现、属主 NAIF 编号或拒绝类别，不记录输入文本。
- 场景的轨道周期与 GM 来源只有一个出处：已校验的任务快照（`MissionSnapshot::orbit_periods`/`orbit_gm_bindings`）；
  没有快照时用与 `interactive_mission_state` 相同、不依赖 GM 的规则 `Engine::interactive_orbit_periods`：只给 TLE 卫星周期，
  根数与 SPK 卫星按轨道来源类型排除，GM 来源为空。界面、导出与无界面截图都经 `orbit_scene_inputs`/`universe_scene_options`。
- 控制通道 `ui.screenshot` 成功时回复 `analyticBodies`：与界面导出标注相同的解析天体目录 id（`WorldSnapshot::analytic_body_ids`）。
  采样轨迹时释放了引擎锁，前后的历元、内核代次与场景修订由 `ensure_screenshot_inputs_unchanged` 比较，任一变化即拒绝。
- 无界面图像（控制通道 `ui.screenshot`、应用 `--screenshot`、CLI `render`）在世界构建后共用一组检查 `automation::check_headless_world`：
  先向引擎记录第一条场景提示，再拒绝带提示的场景，最后拒绝未画出的根数卫星；DEBUG 跟踪记录对象、轨迹与提示数及类别
  （`ok`/`refused_notice`/`refused_elements`），不记录名称或文本。绘制时刻都经 `time.set`（`automation::set_headless_minutes`）：
  CLI `render --minutes M`（默认 0）与应用 `--minutes` 拒绝 NaN 与无穷大，允许场景历元之前的负值；两者输出
  `wrote <path> (minutes: M, eopSource: …)`，有解析天体时另加 `analyticBodies`。CLI `render` 的 DEBUG 跟踪为 `cli::render`。
- 2D 地图的晨昏线太阳与 3D 视图采用相同的解析标注规则：场景输入中有内核天体而太阳不在其中（也不是“内核描述但无链”）时，
  太阳来自解析星历，地图在界面与 PNG 导出中标注“解析星历（精度未验证）”，`Scene::analytic_bodies` 列出 `sun`；没有内核天体时不标注。
  太阳方向的坐标转换失败时保留错误原因。DEBUG 跟踪 `render::map_sun` 记录太阳来源类别、是否画出晨昏线与 EOP 类别（提供/零默认）。
- 未设置 EOP 时，地球自转相关结果（地固坐标系、地面对象的任意坐标系、根数卫星的地心坐标系）按零 EOP 计算。状态、星下点、访问
  与报告的回复用 `eopSource`（`provided`/`zero_default`）标明所用策略。类别只有一条规则 `Scenario::eop_source`（DEBUG 跟踪
  `scenario::eop_source`），`engine::eop_source`、世界快照与场景（`WorldSnapshot::eop_source`、`Scene::eop_source`）都取自它。
  零默认值在每个界面上可见：3D、二维轨道与 2D 地图视图的状态行，以及 PNG 导出（地图与二维轨道画在图上，3D 写入状态栏）都显示
  一行“EOP：零默认值……可用 eop.set 设置”（`ui::eop_scene_label`），排在隐藏天体之后、解析星历标注之前；星系视图不显示。
  `ui.screenshot` 回复带 `eopSource`，应用 `--screenshot` 与 CLI `render` 的输出行带 `eopSource: …`；`report.generate` 的 TXT
  在标题下、CSV 在首行（`# ` 注释）写入零 EOP 行，`report.chart` 写入标题；`propagate.track` 回复带 `eopSource`。设置 EOP 后都不再显示。
- Body selection and camera focus in the UI are view state: `StkApp::central_body` is read from the engine but
  never written back. A UI test checks that selecting any of the 32 bodies, focusing, switching to solar-system or
  galaxy views and resetting the camera leave the saved project bytes, owners, units, undo history, engine clock
  and published object states unchanged.
- A host body that no loaded SPK describes uses the analytic ephemeris, labelled `analytic` with unverified
  accuracy. A host body that a loaded SPK does describe (as segment target, or as the centre of a natural body)
  never falls back to the analytic ephemeris: an epoch with no SPK chain to Earth is an error naming the NAIF id,
  the ET and the ET span of the loaded segments.
- 场景天体与宿主遵循同一规则：已加载 SPK 描述（作为段目标，或作为自然天体段的中心）但在当前 ET 没有到地球链的天体，
  `scene_states` 将其列入 `kernel_unavailable`，场景不再以解析星历绘制它，而是隐藏并给出结构化提示
  `KernelStateUnavailable`（向上追溯到地球为止的祖先同样适用）；PNG 导出与自动化截图遇到该提示时拒绝。没有任何 SPK
  描述的天体在有内核天体时仍用解析星历绘制，并标注“解析星历（精度未验证）”，不阻止导出；地球是精确的地心原点，
  不在此列。没有内核时的全解析场景保持原有说明。DEBUG 跟踪 `render::scene_bodies` 记录各来源的天体数量与目录 id。
- 天体轨迹的采样窗口由历元状态确定，历元处没有状态的天体不采样；引擎在 `unavailable` 中给出类别：`uncovered_at_epoch`
  （已加载 SPK 描述它，但历元处没有到宿主的状态）或 `not_kernel_described`。视图为每个 `uncovered_at_epoch` 天体单独注记，
  轨迹的天体或宿主不在场景中时注记 “SPK trajectory not drawn”，不再静默丢弃（DEBUG 跟踪 `render::add_body_trajectories`
  记录绘制数、缺失天体或宿主数与注记数）。
- 地球属主的轨道根数卫星（GM 已校验）在所有地心坐标系（`ecef`、`itrf`、`j2000`、`gcrf`、`mod`、`tod`、`teme`）中给出状态，
  约定与场景对象相同：位置由同一 ICRF 任务状态经 `frames::transform` 旋转，速度为目标坐标系中 1 s TAI 中心差分。`ecef`
  结果与 `bodyfixed` 一致，访问计算因此可以使用根数卫星。非地球属主的根数卫星仍只提供 ICRF；`ned`/`enu` 需要观测站，
  仍被拒绝。DEBUG 跟踪 `engine::element_frame_state` 记录坐标系、分钟数、时标与属主 NAIF 编号。
- Access solving checks its state dependencies first: both endpoints are evaluated at the window start and stop
  through the same path sampling uses, before any interior sample or refinement. A state that cannot be
  resolved at a bound fails as `AccessError::Dependency` naming the bound; configuration errors such as a
  non-Earth host or a missing tracking target keep their own error.
  区间内部（两端已通过预检）的状态解析失败报 `AccessError::InteriorDependency`：“access dependency unavailable inside
  the interval at M min: …”，错误类别仍为 `dependency`，不返回任何窗口（DEBUG 跟踪 `access::interior_dependency`，
  计算跟踪带 `failed_at_minutes`）。非地球宿主的对象在任何宿主或链查询之前即被拒绝，因此受链覆盖限制的宿主目前不会进入访问计算。
  轨道报告采用同一规则：在任何内部样本之前于首尾报告时刻解析目标（`report::preflight`），端点失败报
  “report dependency unavailable at the {start|stop} bound (M min): …”，两端通过后内部失败报 “… inside the interval at M min: …”，
  错误类别为 `dependency`，不返回部分报告（DEBUG 跟踪 `report::generate_with_resolver` 带 `failed_at_minutes`）。
- 场景修订（`SceneRevision`）携带数据内容标识：内核集标识是按优先级对每个已加载内核的种类、来源与内容 SHA-256
  （二进制 PCK/CK 也计算）做的 SHA-256，不含路径；EOP 标识是对三个数值的规范化位模式（-0.0 视同 0.0）加 source 与
  version 做的 SHA-256，无 EOP 时为空。两者按需计算，相同数据在任何引擎与编辑历史下得到相同摘要。
- 天然卫星属主链有独立数值测试：Moon（经地月质心）与 Titan（经土星质心和太阳系质心）宿主，以及它们拥有的 SPK
  航天器，在每个数值入口（`resolved_host_state`、`mission_host_position`、场景天体位置、`kernel.state` 以地球、属主与
  太阳系质心为中心的结果）上与手工求和、并用手写帧偏差旋转的合成 SPK 边比较。链断开时报错，从不回退到解析星历；
  `object.state` 对这些航天器一律拒绝。卫星属主的开普勒根数
  与内核宿主上的地面对象仍被明确拒绝。
- `object.state` 的 body-fixed 结果经任务状态服务（`MissionSnapshot`）求得。设施、目标及其上的传感器直接由存储的经纬高
  一次换算（地球用 WGS84，其他天体用参考椭球），速度为零，与宿主惯性状态的来源无关；没有自转模型的天体（如 Titan、
  Phobos）明确拒绝。地球卫星及其传感器使用带场景 EOP 的 ITRF 状态，沿用同一模型与 GM 校验。其他天体上的运动对象扣除宿主后按 IAU 模型旋转，以 1 s TAI 中心差分求速度。SPK 卫星及其上的传感器
  以与 ICRF 相同的原因被拒绝。
- `object.subpoint` 的卫星结果由 body-fixed 任务状态换算为 WGS84 大地坐标（同一 GM 快照与拒绝规则），只对地球属主的卫星
  提供；设施与目标返回存储的经纬高。结果标明属主天体（`body`）与基准（`datum`：地球为 WGS84，其他天体为参考椭球）。
  传感器与 SPK 卫星仍被拒绝。
- 轨道报告（`report.generate kind=orbit`）的来源列 `parent_state_source` 使用报告自身的采样网格（`orbit_sample_minutes`，
  11 个时刻），并通过任务状态快照的 `orbit_host_source` 查询宿主状态来源；行数与网格不一致时命令报错，不会产生错位的列。
- 每个会话只有一个 GM 快照来源（`engine::gm_snapshot`）。无界面会话（CLI、MCP、无界面截图）每次操作同步校验绑定的 PCK。
  界面应用在后台校验一次并发布给引擎：画布、侧栏、PNG 导出、访问与报告面板以及界面进程内的控制通道都只用这一结果；
  结果未发布或与当前场景不一致时，轨道根数卫星以 "pending background PCK verification" 拒绝，TLE 卫星不受影响，
  界面线程不读取 PCK 文件。`scenario.info` 的绑定状态取自同一来源。
- 无界面截图与控制通道截图共用一个检查（`automation::ensure_screenshot_elements_drawn`）：任何轨道根数卫星在世界快照中
  没有对象或没有轨道轨迹时拒绝截图，不让它从图中静默消失；拒绝原因取该卫星自己的世界注记（以“名称: ”开头），没有时给出
  通用原因。卫星上的传感器跟随父卫星，父卫星缺失时已被拒绝。
- 多段 SPK 链（如土卫六 → 土星质心 → 太阳系质心 → 地月质心 → 地球）只在每一段都覆盖的时刻可用：宿主解析、场景、
  天体轨迹与 SPK 航天器的 `kernel.state` 在任一段覆盖之外都明确拒绝或留出间隙，不改用解析星历，也不跨边界连线。天体自身的段覆盖该时刻、
  而链上其他段不覆盖时，错误会说明“另一段不覆盖”，与天体自身段已结束的情况区分（`engine::chain_gap_class`）；时刻落在天体自身
  两段之间的空隙时归为 `inside_own_gap`，错误说明是天体自身数据的间隙（“a gap between its own segments”），不归咎于其他段。
  某时刻同一目标有多段覆盖时按 NAIF 优先级取最后加载的段：较高优先级的段不覆盖该时刻时自动改走其他路径；它覆盖、
  但其后的某段不覆盖时不会改用其他路径重试，该时刻没有链（`SpkSet` 按时刻选段，每个目标只选一段）。
- 天体轨迹围绕哪些宿主采样只有一条规则（`render::trajectory_hosts`），界面各视图、PNG 导出、应用的无界面截图、
  控制通道截图与 CLI `render` 都调用它：太阳系视图（或焦点 `solar-system`）取太阳；二维轨道视图取焦点天体；
  球体视图取焦点天体及其目录父天体（地球为地球与太阳，土卫六为土卫六与土星）；地图与星系视图不取。控制通道截图与
  CLI `render` 的默认相机是地球球体，因此取地球与太阳。焦点去空白并转小写；目录外的焦点原样保留且没有父天体，由轨迹查询报错。
- 场景输入（内核天体位置、内核描述但无法定位的天体、ET、天体轨迹、轨道周期与 GM 来源）只有一个来源：
  `Engine::scene_inputs` 由同一次 `scene_states()` 与 `Engine::scene_orbit_inputs`（有任务快照时取快照的周期与 GM 来源，
  否则只取 TLE 周期、无 GM 来源）组成 `SceneInputs`，`SceneOptions::from_inputs` 把它转为渲染选项。CLI `render`、
  无界面截图与控制通道截图都经过这一对函数；界面的三维/Orbit2d 视图、2D 地图与 PNG 导出使用视图缓存的同一组输入
  （`view_scene_inputs`），导出前先按当前历元刷新该缓存，因此导出与所见画面使用同一组输入。`SceneOptions` 只有一个默认值
  （开启标签避让）。
- 界面的三维/Orbit2d 视图、2D 地图与 PNG 导出都从同一个可见场景（`ui::visible_scenario`）绘制：在侧栏隐藏的对象及其上的
  或指向它的传感器不画出，也不参与导出的拒绝检查（未校验的根数卫星与 SPK 卫星被隐藏时不再阻止导出，显示后照旧拒绝）。
  访问线的端点被隐藏时，三维导出不画这条线并在状态行注明，而不是整体失败。
- 界面场景 PNG 导出（Orbit2d、三维与地图视图）与交互视图使用同一个后台校验 GM 的任务状态快照：轨道根数卫星只在快照与当前
  场景一致、且每颗根数卫星（及其上的传感器）都能由快照求出状态时导出；没有快照、快照过期或有卫星无法求解时拒绝导出，
  不写文件，不会让对象从图中静默消失。轨道周期与 GM 来源也取自该快照。
- A `BodyState` is always reported in the selected global `Origin` and carries the
  root-to-body `parent_chain`, including the body itself.
- Angles are radians in code; catalogue constants below are written in degrees because their
  public sources are in degrees.

## Modules

The core lives in `stkcraft_ephem::bodies` (hierarchy, BodyState, BodyFrame, FramePath)
and `stkcraft_ephem::origin` (Origin and `body_state`). Root re-exports are
`stkcraft_ephem::{BodyId, BodyState, BodyFrame, FramePath, BodyError, Origin, GlobalOrigin,
body_state}`.

## Body hierarchy

`BodyId` is a solar-system hierarchy rooted at the Sun:

- Sun
- Mercury, Venus, Earth (Moon), Mars (Phobos, Deimos)
- Jupiter (Io, Europa, Ganymede, Callisto)
- Saturn (Mimas, Enceladus, Tethys, Dione, Rhea, Titan, Hyperion, Iapetus)
- Uranus (Miranda, Ariel, Umbriel, Titania, Oberon)
- Neptune (Triton)
- Pluto (Charon)

`BodyId::parent()`, `BodyId::chain()`, `radius_km()`, `mu_km3_s2()` and `naif_id()` are the
catalogue API. Minor satellites outside this list must be added with a real ephemeris/attitude
source before they can produce a `BodyState`.

## Global origins

`Origin` (alias `GlobalOrigin`) has three values:

| Origin | Status | Definition |
|---|---|---|
| `Geocentric` | Supported | Earth centre; analytic geocentric ephemeris |
| `Heliocentric` | Supported | Sun centre; geocentric vector minus geocentric Sun vector |
| `Ssb` | **Unsupported** | Solar-system barycentre; no barycentre ephemeris is loaded |

`Ssb` returns `BodiesError::Unsupported("solar-system barycentre (SSB) is not implemented")`.
It is never approximated by the Sun or Earth origin. The same rule applies to any body without
analytic ephemeris: `BodyId::Titan`, for example, returns `Unavailable`, not a fabricated state.

## BodyState

```text
BodyState {
  body, origin,
  position_icrf_km, velocity_icrf_km_s,
  attitude_icrf_to_body (unit quaternion),
  angular_velocity_body_rad_s (body-fixed),
  parent_chain
}
```

Velocity is a one-second central difference of the selected-origin ephemeris position. Attitude
is the ICRF-to-body-fixed rotation; angular velocity is the body spin vector in body-fixed axes.

## Body frames and ENU

`BodyFrame` is an orientation frame, not a translation:

- `Icrf`: identity.
- `BodyFixed { body }`: ICRF to body-fixed.
- `Enu { body, lat_deg, lon_deg }`: ICRF to east/north/up at a body-fixed site.

For Earth the body-fixed rotation is the GMST approximation used by `frames::icrf_to_ecef`
(`Rz(-GMST)`). For other supported bodies the IAU pole model is

```text
body_from_icrf = [ R3(W) R1(90deg - dec) R3(90deg + ra) ]^T
W(t) = W0 + Wdot * (t / 86400 s)
```

with constant J2000 pole/RA values and linear W. Supported bodies are the Sun, Moon, Mercury,
Venus, Mars, Jupiter, Saturn, Uranus, Neptune and Pluto. Earth's special GMST path is documented
above. Other satellites return `Unsupported` for attitude rather than inventing a pole.

`FramePath` is an orientation path: an `Origin` plus zero or more `BodyFrame` entries. The last
entry is the active transform; the earlier entries record the root-to-body provenance
(`FramePath::for_body` builds the full chain). `transform_from_icrf`/`transform_to_icrf` apply the
terminal frame. Point translation is separate and comes from `BodyState` or the selected origin.

## API summary

```rust
BodyId::Earth.state(Origin::Geocentric, time)?; // BodyState
BodyFrame::body_fixed(BodyId::Mars).transform_from_icrf(v, time)?;
BodyFrame::enu(BodyId::Earth, lat_deg, lon_deg).rotation_from_icrf(time)?;
FramePath::new(Origin::Heliocentric).with_frame(BodyFrame::body_fixed(BodyId::Moon));
```

## Precision and limitations

- **SSB is not implemented.** No barycentre ephemeris is bundled. Callers must handle
  `Unsupported` explicitly.
- **Minor satellites have no state.** Only Moon is in the analytic ephemeris; other satellites
  are catalogue entries and intentionally return `Unavailable`.
- **IAU poles are constant J2000 values with linear W.** Pole precession/period terms, nutation
  and polar motion are not applied. Earth uses GMST, not full ITRF (no EOP/polar motion).
- **Attitude is not SPK/CK.** A later task must provide kernel-backed attitude when available;
  this core does not pretend that approximate IAU rotation is a CK attitude.
- **No frame translation.** `BodyFrame` rotates orientation only. Use `BodyState` positions for
  origin translation; there is no automatic body-centre translation in `FramePath`.
- 解析天体星历的速度采用 1 s 位置中心差分。场景对象的速度依上文模型分别处理。

## J2000 and ICRF frame bias

The mean equator/equinox of J2000.0 and the ICRS/ICRF are not identical. The frames crate applies
the IAU 2006 frame bias from ERFA bi00/bp00:

```text
B(GCRS -> J2000) = Rx(-deps) Ry(dpsi*sin(eps0)) Rz(dra)
dpsi = -0.041775 arcsec, deps = -0.0068192 arcsec, dra = -0.0146 arcsec, eps0 = 84381.448 arcsec
J2000 -> ICRF = B^T
```

`frame_bias_icrf_to_j2000()` 与 `frame_bias_j2000_to_icrf()` 为公开函数。MOD/TOD 与地固系链在岁差/章动之前
先施加帧偏差。该矩阵在双精度下正交，本身不含岁差、章动或 EOP 模型。

**旋转约定。** IERS/ERFA 的 R1、R2、R3 旋转的是坐标系（被动），而 `Mat3::rot_x/rot_y/rot_z` 旋转的是向量（主动）：
R_i(a) = rot_i(-a)。frames 中所有公开公式都经 `frame_rot_x/y/z` 书写，它们对角度取负。0.1.73 之前，帧偏差、岁差、章动
与极移矩阵直接用了主动函数，因此全部按反方向施加：ICRF 与 MOD/TOD/ITRF 之间相差约两倍岁差角（2026 年约 0.67°）。
现在帧偏差与 IERS 公布的 rb 矩阵相差小于 1e-14；帧偏差加岁差与 ERFA pmat06 测试矩阵相差小于 5e-8；章动与其闭式
结果一致；极移使天球中间极（CIP）在 ITRS 中位于 (xp, −yp, 1)。

**SPK 输入轴。** 依据 [NAIF 参考系约定](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/frames.html#ICRF%20vs%20J2000)，DE440s、SAT441、JUP365 和 MAR099 的框架 1 数据已沿 ICRF 定向。读取器仅在文件通过 SHA-256 校验并与[清单](../assets/naif/kernels.tsv)中的对应摘要一致时采用此规则。文件改名不影响轴选择。参见 [DE440 实测](superpowers/plans/2026-12-21-mission-foundations.md)。

清单外的 SPK、`Spk::parse` 和 `Spk::from_path` 保留平 J2000 假设，使用前须与供应方核实。若已知原始文件沿 ICRF 定向，Rust 调用方可对未校验文件使用 `Spk::from_path_with_frame1_axes(path, Frame::Icrf)`。该接口不校验文件身份。引擎命令仍须校验 SPK。显式 J2000 和 EME2000 转换保持不变。

## SPK type 9 与 13

`ephem::spice` 按 NAIF SPK Required Reading 的布局读取这两种不等间隔状态段。段内依次是：

1. N 个 6 维状态（km、km/s）；
2. N 个历元（自 J2000 起的 TDB 秒）；
3. 每 100 个历元取一个组成的目录，共 ⌊(N−1)/100⌋ 个；
4. 阶数（type 9）或窗口大小减 1（type 13）；
5. N。

段的总字数必须正好等于 7N + ⌊(N−1)/100⌋ + 2，历元必须有限且严格递增，否则拒绝（`Malformed`）。请求时刻在首末历元之外时返回 `OutOfRange`，不外推。

两种类型都取“控制字 + 1”个连续状态，由 `mathlib::num::centred_window` 选取窗口：

- 点数为偶数时，请求时刻落在中间两个状态之间；
- 点数为奇数时，以最近的状态为中心，距离相等时取较早的那个；
- 靠近段两端时，窗口大小不变，并包含首个或末个状态。

- **type 9**：对六个分量各做一次 Lagrange 插值（`num.interp.lagrange`），速度由存储的速度插值得到。
- **type 13**：对每个位置分量，用窗口内的位置和速度拟合 Hermite 多项式（`num.interp.hermite`），速度取该多项式的导数。

本读取器把 type 9 的点数限制在 64 以内、type 13 的窗口限制在 32 以内。这是 STKCraft 对恶意输入设的上限，不是 NAIF 的限制。

0.1.104 之前的读取器使用一种自造布局（开头三个字当作 mid/radius/n，之后每条记录 7 个数），因此真实的 type 9/13 内核会被拒绝或读错；按那种旧布局写出的文件现在会被拒绝。插值结果只与多项式闭式结果和独立计算核对过，尚未与 CSPICE 做 owner-run 对照，精度标为 `unverified`。

## CCSDS OEM 星历求值

`formats::oem::oem_ephemeris` 检查已解析的 OEM（CCSDS ODM 502.0-B-3）能否用于计算，并把它放到内部 TAI 时间轴上，单位为 ICRF km 与 km/s。`OemEphemeris::state_at` 只在覆盖范围内插值。

**时间**

- 整份消息只能使用一个 TIME_SYSTEM（UTC、TAI、TT、GPS 或 TDB）。
- 所有历元经 `formats::timecode` 转换。
- 其他时间系统按类别拒绝。

**对象与中心**

- 所有段必须属于同一对象，即 OBJECT_NAME 与 OBJECT_ID 都相同。
- CENTER_NAME 必须是 `stkcraft-ephem` 天体层级中的天体名称，不区分大小写。质心等其他名称会被拒绝。
- 状态相对于该中心。

**坐标系**

- ICRF 与 GCRF 直接按 ICRF 轴使用。
- EME2000 与 J2000 用 `stkcraft-frames` 的常值帧偏差旋转位置与速度。
- TEME、TOD、MOD、ITRF 等需要速度传递的坐标系暂时拒绝（`unsupported_frame`）。

**插值与有效时间**

依据 [CCSDS 502.0-B-3 §5](https://ccsds.org/Pubs/502x0b3e1.pdf)，每段独立处理。历元严格递增并落在 START_TIME 和 STOP_TIME 内。USEABLE 起止时间缺省为首末样本。可用区间须落在样本范围内，相邻段最多共享端点，共享时刻取后一段。插值窗口可用本段可用区间外的支持点。禁止跨段和外推。

| 段内声明或显式选择 | 阶数 d | 计算方式 |
|---|---|---|
| 均缺省 | 无 | 仅返回精确 TAI 节点，可用区间至少含一个节点 |
| LINEAR | 1 | 两行，六个分量分别线性插值 |
| LAGRANGE | 1 至 63 | d + 1 行，六个分量分别求值 |
| HERMITE | 3 至 63 的奇数 | (d + 1) / 2 行，用位置及速度拟合，速度取多项式导数 |

- 先按整数 TAI 时间匹配节点，直接返回转换后的状态。非节点按与 SPK 9/13 相同的居中规则选窗，只有选中节点才转为相对请求时刻的浮点秒。节点等距时偏左。
- `missing_interpolation` 表示缺少方法，`bad_useable` 表示可用区间无效，`outside_coverage` 和 `coverage_gap` 分别表示区间外与段间空档。只有方法或只有阶数时拒绝求值。
- 对非节点，用 Lagrange 基函数绝对值之和估计放大，Hermite 使用基函数平方和做初筛。令 ε 为 binary64 机器精度。估计值乘以节点数和 ε 超过 √ε，或权重和偏离 1 超过 √ε 时返回 `ill_conditioned`。Hermite 另将时间取反，倒序取点并反号速度，复算后还原速度符号。任一分量相差超过 1e−7 km 或 1e−9 km/s 同样拒绝。这些是防止浮点失稳的工程检查，不能保证轨道插值误差。
- 非地球属主的固连系速度使用相对属主的原始速度。计算 Rv + (dR/dt)r 时固定 r，在 TAI 前后各 0.5 s 仅对旋转作中心差分，避免读取覆盖区间之外的星历。

**文件交换与绘图**

`formats::ccsds` 提供 `parse_oem`、`write_oem`、`parse_oem_xml`、`write_oem_xml`。支持 KVN 和无命名空间的单个 OEM 或只含一个 OEM 的 NDM/XML 子集，适用版本 2.0 和 3.0。XML 按 [505.0-B-3](https://ccsds.org/Pubs/505x0b3e2.pdf) 核对结构和单位，运行时不下载或执行 XSD。保留已建模字段及可选三轴加速度（km/s²），加速度不参与拟合。重写不保留注释、封装形式、排版和数字拼写。协方差、带参考历元的坐标系和未建模扩展不参与求值。原件单独保存。

二维星下点与三维轨道按场景和星历的交集采样，最多 2001 点，通常间隔至少 10 s。三维路径逐点减去当时的属主位置，再加当前属主位置。分段改变、无状态或缺插值模型时断线，即使显示网格没有落入空档。单节点可定位对象。OEM 星载传感器采用中心挂载，保留独立的 `objectId`。挂载卫星提供 `positionSourceId`、位置、速度、属主和插值依据。`object.state` 和轨道报告只查位置状态，不需要计算指向。连续分析核对挂载卫星的可用区段，访问计算还核对跟踪目标。即使网格全部命中有效节点，也不能跨过不支持的区间。

地球卫星的固定方位、仰角在访问与三维视图中都采用 WGS84 椭球局部 ENU 基底。−90° 正下视沿椭球法线向内，可能偏离地心方向。跟踪采用同时刻视线。尚不支持安装偏移和飞行器本体姿态。

[实测方法和结果](superpowers/plans/2026-12-21-mission-foundations.md)包括 NASA ISS 公开产品和独立 ERFA、SciPy 复算。轨道物理精度与 STK 一致性仍为 `unverified`。
