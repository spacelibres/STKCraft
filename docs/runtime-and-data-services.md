# 主程序：计算后台、NAIF 数据服务与双端前端

> **Last reviewed:** 2026-12-23 · **Last updated:** 2026-12-23 · **Change:** minor · **Status:** 本机计算与单工程 HTTPS 可用。Rust 客户端已验证回环恢复，浏览器已验证离线重放。英文镜像待审。

本文是[主架构](architecture.md)的运行时合同，落实[全局规划](project-plan.md)的基础优先顺序。STKCraft 的 Web 与独立程序必须通过同一计算接口调用后台。轨道传播、星历、姿态、访问、事件、批量分析和报告生成在计算后台执行；前端负责交互、视图状态、结果播放与 GPU 渲染。

用户确认科学交换直接采用适用 CCSDS 蓝皮书的消息与官方 schema，默认不增加自有 Protobuf/DYN 科学格式。下面的任务/资源控制契约与标准科学载荷分开；[科学数据交换约束](scientific-data-exchange.md)优先于本合同早期的自有二进制状态布局假设。

“后台”是执行边界，不强制等于公网服务器：独立程序默认使用随程序提供的本机后台，Web 默认调用显式配置的远端后台，两者可调用同一受支持的远端部署。离线 Web Worker 是受限部署配置，不能未经验证声称支持与服务器相同的任务规模。


**交付边界：** [设计校准](design-realignment.md)区分本机科学就绪、共享客户端/服务合同与高级分发。完整本地原件是有效设计路径；不以签名字节块服务先行作为本机闭环验收条件。第 6 节列出已实现的只读接口和待验范围。

## 1. 四个角色及所有权

| 角色 | 拥有的内容 | 不承担的内容 |
|---|---|---|
| 前端：原生 egui 或 Rust/WASM Web UI | 相机、选择、面板、播放游标、可视图元和显示缓存 | 正式轨道传播、内核来源选择、访问求解、数值报告计算 |
| 计算后台 | Engine 会话、场景修订、命令、科学核心、任务调度、结果有效性、分析产物 | GUI 状态；根据下载顺序或相机位置更换科学模型 |
| NAIF 数据服务 | 原件与目录读取、真实性验证、传输、配额、块缓存、资源准备与租约 | 自行定义时间/框架、选择替代星历、改变场景 |
| 数据分发端 | 选定的官方原件、签名目录、不可变描述和数据块 | 用户场景的默认接收、用户任务求解 |

计算后台可以在本机、局域网或远端；数据分发端可以独立部署。远端计算服务与远端数据分发服务是不同角色，即使最终部署在同一台机器，也不混合其 API 和权限。

```mermaid
flowchart TD
    W[Web 前端] --> C[统一计算客户端契约]
    D[独立程序前端] --> C
    C --> L[本机后台]
    C --> S[远端 Rust 后台]
    L --> E[Engine 与同一科学核心]
    S --> E
    E --> N[NAIF 资源准备接口]
    N --> P[本地原件与已验证缓存]
    N --> R[受信数据分发端]
    E --> O[版本化状态块与分析产物]
    O --> W
    O --> D
```

图表示执行与数据流，不授权 Cargo 反向依赖。前端渲染和播放可做显示插值，但不得作为后台计算的科学输入。

## 2. 三种部署配置

| 配置 | 计算位置 | NAIF 数据位置 | 生命周期 |
|---|---|---|---|
| 独立程序默认 | 本机后台线程/受管工作进程，UI 线程不跑重计算 | 外部基础资源、本地只读资料库和受控缓存；按策略联网 | 随程序管理，不要求另装云服务或公开监听端口 |
| Web 或独立程序连接服务器 | 显式配置的 Rust 计算服务 | 后台服务器管理的数据服务 | 任务和产物可按服务声明的保留策略持久化，前端断线不自动取消任务 |
| Web 离线配置 | Rust/WASM Worker，使用同一科学核心的已验证能力子集 | 浏览器已准备且可用的基础包、块及配额 | 页面/Worker 生命周期有限，不承诺浏览器退出后计算继续 |

独立程序可切换远端后台，但不能默默发送本地场景。后台切换创建新的后端会话，重新核对协议、能力、输入同步范围和版本；不沿用另一个后端的 taskId、会话状态或有效性承诺。

Web 通过远端后台调用所有该后台已开放的任务，不以浏览器是否具备原生文件系统、MCP server 或大型内核内存容量限制后台能力。浏览器中不存放服务器 NAIF 库作为前端启动条件。离线 Worker 则必须自行准备其实际需要的数据，缺少覆盖时明确拒绝。

## 3. 科学核心仍属于系统

科学代码编译进后台程序；可验证的同一部分也可编译进离线 Worker。“系统核心”不等于“浏览器主线程”。

| 系统层 | 归属 |
|---|---|
| L0 `time` | TAI/UTC/TT/TDB、具名时间政策与版本化时间上下文 |
| L0 `frames` | 框架解释、位置和速度变换、姿态语义与 frame 依赖 |
| L0 `ephem` | 有界内核解析、段优先级、参考中心图、覆盖与记录计划、数值求值 |
| L0 `astro`、L1 `scenario/access` | 用户轨道传播、场景语义、访问和事件计算；消费固定上下文 |
| L2 `report` | 后台生成科学报告与数据表；前端可呈现或下载已生成内容 |
| L3 `engine` | CommandSpec、会话、场景修订、准备屏障、任务编排、来源准入和结果提交 |

保留低层 `StateResolver` 并补强历元、原点和来源合同。resolver 必须捕获不可变 PreparedMission，而不是在每个采样时重新读取全局可变内核表。L0/L1/L2 不依赖 L3/L4 的资源客户端或网络作业 API。

原始字节缓存属于数据服务，位置/速度/访问结果缓存属于计算后台，GPU 网格与相机 LOD 缓存属于前端渲染。不能用内核文件数量作为三者共同版本号。

## 4. NAIF 是必需数据基础

正式太阳系星历和相关几何计算使用选定、核验、锁定的 NAIF 配置，缺失时返回原因，不静默使用解析近似、系统质心或零坐标替代。相同对象相对自身的零状态是恒等式；显式用户轨道传播不是自然天体星历回退。

| 数据 | 准备规则 |
|---|---|
| 固定目录、身份/能力及所选 LSK/PCK/GM 输入 | 初始化读取所选时间/常数配置的必需资源；核心解释语义。签名分发目录仅在采用对应远端模式时准备。 |
| DE440s 基础 SPK | 默认本机/服务器配置提供约 31.2 MiB 的独立基础资源，校验并索引后宣布相应基础可用 |
| 任务 FK/SCLK/IK | 对应任务打开时准备，不在启动时读取所有任务定义 |
| 大型 SPK、BPC、CK，后续受支持的 DSK | 按目标、原点、frame 和时间需求取得相应记录/块 |

基础就绪与任务就绪分开。DE440s 不包含所有行星实体中心；例如土卫六到土星中心的状态需要区分 606、系统质心 6 和实体中心 699。不能按文件体积命名精度档位。

LSK、PCK、FK 能被读入，不等于它们已经影响正确的时间或框架转换。当前实现的时间政策与外部表不一致时明确报告，不悄悄改写政策。现代 NAIF ICRF 来源的 J2000 标签不应再被任意叠加传统框架偏置。CK 时间需要正确的 SCLK 语义。SGP4 等传播模型使用其规定常数，不自动被外部 GM 替换。

## 5. 从请求到任务结果

1. 前端提交版本化命令、参数、请求 ID、会话 ID，以及变更场景时的 expectedRevision。身份凭证属于传输层，不进入场景参数。
2. 后台核对会话权限和修订，冻结所用场景、模型参数和输入内容引用。
3. 核心计划器解析 NAIF/时间/frame 依赖。缺目录、定义或索引时返回 NeedsPlanningInputs；经已授权的资源准备取得输入后有界重规划。纯计划不隐式联网。
4. 输入齐备后冻结科学 planId、数据 snapshotId，服务准备所需完整原件或精确数值块并保持租约。
5. 准备屏障完成后，后台执行科学计算。积分、事件细化和访问循环内部不发 HTTP；超出声明的时间包络时显式建立扩展计划，不原地换源。
6. 后台发布可验证的状态块或分析产物，附软件/求值器版本、场景修订、dataSnapshotId、时间/frame/origin、单位与质量说明。
7. 前端只接受匹配当前请求和修订的结果，再进行显示。相机缩放、旋转、播放暂停不会重跑科学求解。

准备计划必须覆盖插值所需邻点、参考中心链、frame/姿态链以及已启用光行时修正的扩展时间，而非仅检查用户起止时刻。几何状态与视状态的修正模式属于任务输入；后续支持的修正不得默默改变既有查询语义。NAIF 之外的 EOP、重力场和大气/空间天气输入也固定内容身份和有效范围；NAIF 不替代这些数据。

任务固定的科学数据快照与场景修订分别记录；一个数据 snapshotId 不能证明结果属于当前场景。后台可以保留不同修订的结果，但旧结果不得覆盖新场景视图。

## 6. 统一客户端与传输

L3 的 `stkcraft-compute-api` 提供 `ComputeClient` 和可序列化的值类型。`stkcraft_engine::LocalClient` 绑定一个独占借用的引擎，无需图形环境或网络。能力清单直接来自 `CommandSpec` 的效果、参数 schema 和引擎的后台任务清单。用 `stkcraft-cli info --compute` 查看本机全部能力。只读客户端仅开放只读效果。接入外部调用时仍须由服务端限制工具和文件范围，本地访问模式不提供远端认证。

**本机协议 v1。** 创建连接后调用 `snapshot`。构造 `Request` 时填写 `protocolVersion`、正整数 `requestId`、最近的 `expected` 快照、`method` 和 `params`。快照包含进程内连接 ID、客户端修订、引擎场景修订、场景是否存在、已加载内核集合及 EOP 的摘要。每次成功的非只读命令都会推进客户端修订，包括时间轴编辑。工作线程另行核对实际使用的科学输入。仅移动播放游标不会使正在执行的固定区间失效。请求 ID 在连接内严格递增，已进入调度的 ID 在失败后也不能重用。同步便利方法 `execute` 自动分配 ID，建议同一连接统一选择自动或显式编号。

**容量和结果。** 方法名上限 128 字节。参数树最多 64 层、262144 个值。每个值计 16 字节，另加键和字符串的 UTF-8 字节，合计最多 8 MiB。这是解码后的参数预算，传输仍须在解析前限制报文。每个引擎同时允许一项分析，原生任务经单结果通道交付。`submit` 返回即时结果或本连接的任务句柄。轮询 `poll`，状态为 `running` 或 `cancel_requested` 时继续等待。终态为 `completed`、`failed`、`cancelled`、`stale` 或 `interrupted`。只有完成时带计算结果。失败原因用稳定的错误分类表示。终态仅可读取一次，任务结束后不能重复提交产物。关闭客户端会请求取消，不能跨连接恢复。WASM 本地后端只同步执行，不声明后台任务。

CLI 脚本、报告、control、MCP 和原生界面的长分析共用引擎准入和发布检查。control 仍使用连接线程，桌面仍持有引擎锁来准备快照和接收结果。

### 已实现的只读 HTTPS 接口

`stkcraft-server` 是独立的原生 Rust 进程。每个进程装配一个工程、一个只读 `LocalClient`，只授权一张客户端证书。工作站的 CLI、桌面或 stdio MCP 不会自动启动它。下例由工程所有者在本机启动，默认只绑定回环地址并输出选定端口。

```text
stkcraft-server --project mission.stkcraft --eop-file finals2000A.all --cert server.pem --key server.key --client-ca ca.pem --client-cert client.pem
```

- 启动前由所有者准备私有 CA 直接签发的两张叶证书。服务器证书的 IP SAN 必须与地址匹配。证书和密钥均用单项 PEM，密钥文件使用仅所有者可读的未加密私钥。服务端只需客户端的公开证书。验证 TLS 1.3 证书链后，额外检查客户端叶证书。服务不接受明文或匿名请求。证书轮换需要重启。显式 `--bind` 只接受回环、IPv4 私有地址或 IPv6 唯一本地地址。对局域网开放前须另行确认权限和网络边界。
- 日表仅在指定 `--eop-file` 时重绑，沿用工程的摘要和预测许可。无此绑定时略去该选项。可同时指定 `--kernels` 和 `--kernel-focus`。远端命令不接收主机文件名。核对 `scenario.info` 的 `eop.sha256` 与结果中的 `dailyEop.sha256`。快照的 `eopSha256` 还覆盖模型、预测许可、是否载入，不能当作原件摘要。
- 其他 Rust 工程依赖 `stkcraft-compute-https`。在 I/O 线程调用 `HttpsClient::connect(addr, ca_pem, client_cert_pem, client_key_pem)`，再使用与本机相同的 `ComputeClient`。每次请求建立独立连接。先查 `capabilities()` 和 `session()`，仅提交列出的只读命令。后台任务为 `propagate.track`、`access.compute`、`timeline.compute`、`report.preview`。轮询直到终态。取消的首个回执是 `cancel_requested`。
- HTTP/1.1 每次连接一项请求，需 `Host` 和 `X-STKCraft-Protocol: 1`。POST 使用 `application/json`，显式提供 `Content-Length`。默认拒绝 Origin。所有模式均拒绝压缩与分块传输。连接并发上限 8，单连接 I/O 时限 30 秒，头部上限 16 KiB 和 40 项，JSON 请求上限 8 MiB，响应上限 32 MiB。超限返回 413，缩小查询区间后用新编号提交。连接满时关闭新连接，控制面忙时返回 503。
- `GET /api/v1/session` 握手。`GET /api/v1/sessions/{sessionId}/snapshot` 返回同一组能力、修订、来源摘要、已登记最大请求号与保留的任务。场景内容通过查询命令读取。响应封套为 `kind` 和 `data`，类型见 `stkcraft_compute_api::Response`。
- `POST /api/v1/commands` 接收协议 v1 的 `Request`，参数为对象。请求号取 1 到 2⁵³−1，按会话递增。即时返回 200，受理任务返回 202 与 `sessionId`、`requestId`。对同一已登记编号仅接受完全相同的请求字节。缓存最近一次已登记的提交答复及最近一次受理的任务，后者不因轻量查询而丢失。不同正文、过期请求号和旧快照均返回 409。权限拒绝为 403，执行拒绝为 422 或 409。遇到断线或不确定的回执，先重连核对握手，绝不自动换号重算。
- `GET /api/v1/tasks/{sessionId}/{requestId}` 可重复读取终态。`POST /api/v1/tasks/{sessionId}/{requestId}/cancel` 的正文是 `{}`。HTTPS 或 WSS 观察到终态前仍占用任务名额。下一次受理任务会替换前次终态，找不到句柄返回 404。重启会更换会话 ID 并清空内存状态。当前没有跨重启恢复、独立产物存储或浏览器跨域接入。

### 只恢复原任务

- 提交前用下一个未用的请求号创建 `stkcraft_compute_api::remote::Recovery::new(client.session(), request)`，在内存中保留该对象。只提交一次 `request()`。丢失受理回执或断线后，新建客户端并调用 `verify_retained(&recovery)`。两个 Rust 客户端均核对后台、会话、完整快照和保留票据。核验和状态读取都不提交命令。
- `POST /api/v1/tasks/{sessionId}/{requestId}/verify` 的正文为原命令字节。服务端核对保留的 SHA-256，不轮询、不占用新请求号、不启动线程。只有 202 且票据相同才可继续。正文不同返回 409，未知或已替换的票据返回 404。旧版服务可能没有该路由。核验失败时停止恢复，禁止自动改用命令接口或新任务。
- 把校验过的进度交给 `recovery.observe(session, progress, sequence)`，WSS 传通知序号，HTTP 传 `None`，包括取消回执。拒绝时停止。只有 `stream_after()` 返回序号才可续订，改用 HTTP 后继续轮询。收到终态通知后，即使下载中断，恢复时也须核对阶段、错误、求值次数、请求与完整快照，再校验科学结果。本机已知票据被替换时，调用在发出请求前返回 `Error::Protocol`。核验与下载之间也可能发生替换，收到 404 时停止。

### 只读 WSS 任务通知

- 先检查 `supports_events()`。两端只识别 HTTPS 握手响应头 `X-STKCraft-Events: stkcraft.events.v1`。旧服务缺少声明时直接使用有界 HTTPS 轮询。WSS 与 HTTPS 共用端口、TLS 1.3 和获授权的客户端证书。只接受 `/api/v1/events` 与 `stkcraft.events.v1` 子协议。原生端使用原协议头。浏览器要求启用 `--web-dir`、原始 Host 与严格同源的 HTTPS Origin。禁止明文降级。
- Rust 客户端调用 `subscribe(ticket, after)`，原生端在独立 I/O 线程调用 `EventStream::recv`，WASM 在事件循环中调用 `BrowserEvents::try_recv`。每个连接只发送一个 `Subscription`，首次序号为 0，续订传最后一条已校验的序号。原生端返回空值表示连接结束，浏览器返回空值表示暂时没有缓存通知。关闭订阅不会取消分析。
- `progress` 携带后台、会话、任务、请求、场景修订、数据快照标识、同一任务内从 1 开始的序号与 `Progress`。当前任务 ID 等于会话中的请求号。`dataSnapshotId` 是带协议域、后台 ID 和完整 `Snapshot` 的紧凑 JSON 的 SHA-256，仅标识本次会话快照。跨会话核验仍使用文件与计算上下文摘要。通知只报告实际观测到的变化。求值次数没有已知分母。只有经 HTTPS 取回且与终态对应的结果可用于分析。
- 每个订阅最多约每 100 ms 检查一次后台状态。最近 64 条不同状态保留在任务内存中，单帧与单消息限 4 KiB，订阅占用 8 个连接中的至多 2 个。每次订阅约 25 秒后结束，慢连接可能更早关闭。服务端只在状态读取期间持有会话锁。首次观测到终态后任务名额释放，下一个已受理的任务会替换历史和结果。
- 历史不足、序号超前、终态无后续通知或任务被替换时，服务返回 `resyncRequired`。重新握手，核对完整快照和保留票据，再通过 HTTPS 读取原任务。任务已替换时停止。浏览器在断流后最多自动续订两次，静默、缺口或超出重试次数时回到有界轮询。网络完全中断后可在当前页面手动恢复。服务重启后不能继续旧任务。
- 任务终态响应含外层在内须满足 32 MiB 限制，编码成功后才发布完成通知。留存的 `413 response_limit` 优先于历史进度。订阅端收到 `resyncRequired` 后须核验原请求再下载，重复读取同一票据仍返回相同错误。停止轮询，保留上次核验的结果，由用户决定是否缩小范围。

下表描述完整目标，实际支持范围见上文。

| 入口 | 设计合同 |
|---|---|
| 本机 LocalClient | 有界消息队列或受管 IPC；不为桌面默认模式开公网端口 |
| `POST /api/v1/commands` | 统一命令提交，返回结果或 accepted/taskId |
| `GET /api/v1/sessions/{id}/snapshot` | 当前会话修订与全量状态，用于初始化/重同步 |
| `GET /api/v1/tasks/{id}` | 任务状态、attempt、进度、失败原因和产物引用 |
| `GET /api/v1/artifacts/{id}/manifest` 及有界数据块 | 大结果按需读取，不把无限轨迹放入单个消息 |
| WSS 事件订阅 | 状态变化、进度和结果通知；可退回有界轮询 |

现有 localhost JSON-lines control 和 stdio MCP 保留为同一引擎的适配器；浏览器不能直接连接原始 TCP，所以不能把现有 control 端口当作已完成 Web API。

握手返回 protocolVersion、backendId、可用命令与计算能力、格式/类型、任务及结果上限、软件版本、会话/产物保留信息。能力不足必须明确拒绝，不能在客户端模拟成功。

控制消息有大小、嵌套和对象数量上限。科学产物采用适用蓝皮书允许的消息格式与分段，不定义默认自有二进制状态记录。标准读取器保留数值、时间、frame/origin、单位与缺失值语义，再建立内存视图；数据/模型缺口不能填零。压缩解码同时限制压缩前后大小，不因小网络响应触发无限分配。

文件参数需要区分 native 本地路径和远端 artifactId。浏览器不能把本机绝对路径当作服务器路径；服务器也不能按客户端传入的任意路径读盘。上传与同步只包含该任务明确选择的输入，不自动发送用户标准库、其他项目或设置密钥。

### 同源分层时间轴

工程所有者可在上述服务上显式启用浏览器入口。安装 Rust 的 `wasm32-unknown-unknown` 目标，使用与 Cargo.lock 一致的 `wasm-bindgen-cli` 0.2.130。此处选用它的 `deno` 输出模式生成自行加载 WASM 的 ES 模块。运行时只用浏览器，未引入 Deno 或手写脚本。按实际工程配置提供证书与外部数据。

```text
cargo build --locked --release -p stkcraft-web --target wasm32-unknown-unknown
wasm-bindgen --target deno --no-typescript --out-name stkcraft --out-dir target/web target/wasm32-unknown-unknown/release/stkcraft_web.wasm
stkcraft-server --project mission.stkcraft --eop-file finals2000A.all --cert server.pem --key server.key --client-ca ca.pem --client-cert client.pem --web-dir target/web
```

- 只使用自己构建且信任的目录。服务启动时读入固定的模块和 WASM 文件，分别限 2 MiB 与 16 MiB。可选白色图标由所有者提供，见 [ATTRIBUTION](../ATTRIBUTION.md)。更新构建后重启。私钥留在各自主机的证书配置中，禁止放入资源目录。
- 在已信任服务器证书且配好获授权客户端身份的浏览器里，打开服务打印的 HTTPS 地址。只接受监听 IP 和端口对应的 Host 与同源 Origin。只有首页、绑定模块、WASM 及可选图标的 GET 可以省略应用协议头。禁止跨源请求。默认未启用 Web 时保留原生客户端限制。
- 其他 Rust/WASM 工程可通过 `stkcraft_compute_web::BrowserClient::connect().await` 连接当前页面同源的服务，以 `session()` 读取能力和快照，构造 `Request` 并调用 `submit(&request).await`，按返回的 `Ticket` 调用 `poll` 或 `cancel` 并等待终态。多个客户端共享请求编号与单个任务名额。冲突时先读取新会话状态。
#### 三维工作区与时间联动

- 参照 [STK 时间显示与动画](https://help.agi.com/stk/content/training/L1_BuildScenarios.htm) 的时间游标联动。Web 入口展示工程对象树、地球视口、可切换的明细栏和底部轨道。没有已保存的视图时也可查看工程对象。
- 选轨定位起点对象。点地球上的标记或对象树可反选相关轨道，重复点击轮换同一对象关联的轨道。拖动地球旋转，滚轮缩放。相机不会改变工程时刻。右上工具可调整轨道高度、展开或收起明细。窄屏默认折叠对象树。
- 只读 `object.state` 以 `bodyfixed` 和当前 TAI 分钟取数。逐个核对快照、对象 ID、历元、地心原点、单位、EOP 和星历集合摘要。拖动时旧位置失效，播放时备齐下一帧再推进。过期帧不可覆盖新选择。连线只标记相机可见且原始轨道窗口覆盖当前时刻的两个端点。
- 仅支持地球场景。最多加载 4096 个对象名称，每帧优先取八轨端点及另外一个选中对象，无轨道时最多先取 16 个。无状态的对象不猜测坐标。复用原生相机与椭球遮挡检测。地球贴图来自 [Solar System Scope](https://www.solarsystemscope.com/textures/)，见 [ATTRIBUTION](../ATTRIBUTION.md)。亮度仅用于显示，不表示太阳照射。浏览器状态与计算服务分开验收。


- 视图载入只读场景、对象名称与已保存轨道。显式运行 `timeline.compute`。最多 8 条轨道和 20,000 个窗口。仅对具有同方向公共端点的轨道开放按不同对象计数的条件。浏览器中的上下移动、紧凑视图、独显、隐藏、缩放、播放及跳转不改写工程或导出。下载文件是结果对象的紧凑 JSON，页面显示该文件的 SHA-256。
- 悬停或用键盘聚焦轨头可查看筛选条件。原始轨下方的并集 `any`、全轨交集 `all`、可选同时可见 `coincidence` 和空档 `gaps` 共用游标，均计入隐藏轨。交集要求每条筛选轨都成立，同时可见按不同对端对象 ID 计数。零段仍可选，未请求门槛时不显示同时可见轨。
- 选择片段会定位到相应的明细页，每页六段。选中原始轨时，前后跳转遍历可见原始轨。选中结果轨时只在该序列内跳转。片段及总时长悬停显示整数纳秒。像素宽度和舍入标签仅供显示，计算时使用下载的 JSON。
- Web 仅接受 `interval-set-tai-v2` 和本机已登记的累计公式证据。按有方向的端点、筛选条件与求解摘要匹配每条轨道，逐条检查 TAI 纳秒、来源总量、并集与空档分割及同时可见成员。旧响应、缺失或矛盾的证据不会进入显示或下载。更新后台与 Web 后刷新会话并重新计算。客户端不重新求解访问，也无法通过摘要独立验证模型精度。
- 在 Web 时间尺选中一条原始窗口，展开表格下方的时钟。每个端点显示固定的分析边界，或相对场景历元的 TAI 纳秒下界、估计与上界。搜索半径仅在交越落入搜索区间时成立。未满足的筛选条件按本次求解的数组从 0 编号。换窗时同步更新。集合轨与空档不继承原始窗口的界限。
- Rust 调用方可启用 `stkcraft-compute-api` 的 `access-evidence` 功能，向 `timeline::evidence::checked_access_events` 传入 `stateContext`、场景历元、分析范围（TAI 分钟）和已固定的 `access.contextSha256`。取自同一响应的摘要仅检查内部一致性。`None` 表示证据不通过，空向量表示响应有效且未检出窗口。
- 在原生时间轴选中原始轨道窗口，点击窗口数旁的时钟或按 B（`ui.timeline.bounds`）。Alt+↑ 和 Alt+↓ 切换轨道。展开后明细跟随游标，进入空档或选择集合轨时清除原始窗口明细。固定边界没有搜索半径。端点以相对场景历元的 TAI 纳秒显示，时长范围仅覆盖分析时段。
- 选中集合轨的窗口可用同一时钟键查看起止来源。Web 展开「窗口来源」。轨道编号跟随显示标识，悬停可查完整摘要。在集合窗口内移动游标可查看最近经过的段内变化，首次变化之前预览第一项。集合轨按左闭右开选择。进入与退出用正负号标识。缺少相邻分析时段时显示横线，零表示该侧没有已检出的活动轨。
- 在只读 `timeline.compute` 请求加 `includeTransitions: true`，或在 Rust 读取 `Comparison.transitions`。默认响应保持原样。模型 `directed-transitions-tai-v1` 的 `intervalReport.transitions.changes` 按场景 TAI 历元偏移 `offsetNs`（有符号十进制字符串）升序分组，包括分析起止。最多 8 轨、20000 段、40002 个时刻。每个 `edges[].source` 是 `transitions.sources` 中从 1 开始的序号，用 `fromId`、`toId` 和 `contextSha256` 找回原轨。按从 1 开始的 `window`、`side` 和 `clipped` 区分同刻事件。无来源的时段端点保留空列表。
- 同刻退出和进入统一处理。相邻正时长段由 `before`、`after` 描述，域外为 null。隐藏轨参与 `trackCount`。只有指定公共端点和门槛才有去重后的 `memberIds` 数组，否则为 null。`opens`、`closes` 只列出改变开闭状态的结果轨。连续覆盖期间即使成员发生变化，这两个列表也可能同时为空。客户端对照已校验的原始事件检查每个结果窗口，不从视图补算缺失结果。求解摘要只用于一致性检查，来源的交越半径不能转成集合精度。
- 原生 Rust 调用方用当前修订和求解结果调用 `stkcraft_engine::intervals::evidence`。用 `matches_source` 核对有序端点和完整分析时段，用 `TrackFilters::matches_access_context` 核对 `stateContext`。发布前复核修订，从同一份证据读取 `events()` 与 `context_sha256()`。空切片表示计算成功但未检出窗口，缺少证据时不能给出时间界限。
- 后台声明 `includeTransitions` 时，浏览器请求并校验完整变化明细。未声明时沿用原响应格式。同一视图重算期间保留上次核验的时间轴、摘要和下载字节，新结果通过检查后一起替换。切换选择或成功载入另一场景时清空当前显示。重连需要保留原页面和服务会话。离线测试见 [P2ba](superpowers/plans/2026-12-21-mission-foundations.md)。

### 按持续时长筛选

只读 `timeline.compute` 可传 `minimumDurationNs`、`maximumDurationNs` 或两者。两端含等号，单位为 TAI 纳秒，值为从 0 到 2¹²⁸ − 1 的十进制字符串。禁止符号、前导零、空白、指数、小数、JSON 数字、空值及倒置范围。只设一端时另一端不限。两端都省略时原始响应不增加字段。该筛选对应 [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) 的有序区间列表按时长筛选。

下例取自 P2ay 的 clip 工程。用同一时长设置上下界，选出恰好 41.257781982 秒的区间。

```json
{"name":"Europe","minimumDurationNs":"41257781982","maximumDurationNs":"41257781982","includeTransitions":true}
```

- 读取 `intervalReport.durationSelection`。原始轨、并集、交集、空档与可选的同时可见轨各自筛选。来源轨按 `intervalReport.sources` 的规范顺序排列，按 `fromId`、`toId` 和 `contextSha256` 关联到原始轨。隐藏轨仍参与计算。各轨的 `numbers` 为原窗口数组从 1 开始的行号。`originalCount` 表示原始行数，`count` 与 `totalNs` 只计选中行。空选择仍保留来源。
- 完整分区始终先计算。筛选不改变 `any` 或 `gaps` 的原始窗口，不跨轨抵消覆盖。独立筛选后的两轨时长之和可以小于分析域长度。请用完整分区判定空档。阈值比较使用估计端点的整数差，实际跨越时间仍可能存在不确定性。
- 核对 `sourceSetSha256` 和可选的同时可见轨上下文。选择摘要为去掉自身顶层 `contextSha256` 后，对对象键排序的紧凑 JSON 做 SHA-256。它只检查一致性。跨任务重放仍需独立留存的完整结果摘要。更改筛选请求后另起任务。
- Rust 的 `stkcraft_compute_api::timeline::durations` 需启用 `access-evidence`。用 `DurationFilter::new(Some(41257781982), Some(41257781982))` 建立条件，调用 `selected_durations(bytes, expected_sha256, filter)`。原始字节必须含变化明细。无筛选的归档允许重新选择。已筛选归档还必须与所给条件及重建的选择完全一致。Web 收到结果时按相同规则核对请求与索引。

#### 原生时间轴

- 按 `F` 或点轨道工具栏的漏斗图标打开筛选。可在 ≥ 和 ≤ 两栏输入最短或最长时长，也可只填数量。这里使用 **TAI 秒**，保留整数部分，小数点后最多 9 位。输入 `41.257781982` 等同于命令参数中的 `"41257781982"` 纳秒。比较使用已求解的端点，界面显示的小数舍入不参与比较。
- `N` 留空表示不限制数量。填入 1 至 20001 的整数，无符号、空格或前导零。点左端或右端箭头选择最前或最后 N 段。输入框内按 `Alt+Home` 或 `Alt+End` 也可切换方向并定位到数量框，对应命令 `ui.timeline.first_intervals` 和 `ui.timeline.last_intervals`。新筛选默认取最前 N 段。每轨先比时长，再取首尾。三栏不可同时为空。
- 用 `Tab` 切换输入框，`Enter` 应用，编辑时按 `Esc` 放弃草稿，按 `Shift+F` 清除。命令面板支持 `ui.timeline.duration`、`ui.timeline.apply_duration` 和 `ui.timeline.clear_duration`。无效范围保留上次生效的结果。条件仅适用于当前会话，重算保存的视图或更换场景版本后清除。
- 例如，在 ≥ 输入 `600`，按 `Alt+End`，在 N 输入 `6`，按 `Enter`。等价于 `minimumDurationNs` 为 `"600000000000"` 且 `lastIntervals` 为 `6`。窄表每段分两行，编号对应开始时刻，时长对应结束时刻。点任一时刻跳到对应边界，点编号或时长跳到中点。
- 每条来源轨与合并轨独立筛选。表头显示命中数、原行数和命中时长。空轨上的漏斗表示现有区间全部被筛掉，可悬停查看原行数。表格按命中顺序分页，行号、片段提示及 `B` 键详情保留原编号。上下键在当前轨的命中边界间跳转，按住 `Shift` 时只查可见来源。隐藏轨仍参与完整合并。片段标记、缩放和标尺吸附只使用命中的区间，仍可自由拖动播放头。
- 筛选只改变区间显示及定位。原始分区、时序曲线、报告、已有播放标记、工程文件和复制的 CSV 保持完整。筛选后未命中的时段不能据此认定为可见性缺口。

#### Web 时间轴

- 已有结果时点漏斗或按 `F`。两个时长框均可留空，边界包含在内，单位为 TAI 秒，最多 9 位小数。N 可单独使用。点首尾箭头，或在输入框按 `Alt+Home` 或 `Alt+End` 选择方向并定位到 N。填入 1 至 20001 的整数，不允许符号、空格和前导零。N 留空保留全部时长命中。
- 按 `Enter` 在本地应用，`Esc` 放弃草稿，`Shift+F` 清除。三项全空、格式错误或时长范围倒置时，原筛选继续生效。例如在下限输入 `600`，按 `Alt+End`，输入 `6` 并按 `Enter`，每轨按时间顺序显示最后六段时长至少 600 秒的区间。
- 片段、表格和上一个／下一个窗口都按命中结果导航。来源轨只在可见或独显的轨道中跳转，合并轨只在本轨跳转。表格每页最多 6 段，保留原编号。拖动游标可查看命中窗口内的来源变化。统计包含隐藏轨，合并结果以全部来源为准。原有区间全被筛掉时显示漏斗，原本为空的轨道保持空白。
- 编辑、应用和清除均不提交任务。顶部计算按钮仍请求不带筛选索引的完整轨道。要在文件中保留索引，先应用条件，再点“计算依据”中下载按钮旁的计算图标。客户端连接前固定已应用参数，核对后台声明的字段类型，遇到不支持的条件拒绝提交。重连只按原请求核对原任务。
- 客户端根据完整轨道与原请求复核 `durationSelection` 和 `ordinalSelection`，缺少、多出或不匹配的索引均拒收。通过后按原请求初始化显示。计算期间或核对失败时原结果仍可查阅。切换视图、改变同时可见门槛或成功刷新场景会清除原结果。
- 下载保存完整后台应答，文件名为 `timeline-<SHA-256>.json`。摘要对应完整文件字节，悬停提示说明后台索引种类。本地改动不会更新文件中的索引或文件名。摘要用于比对内容，不能认证签发方。

### 逐轨选取最前或最后若干段

在 `timeline.compute` 中，`firstIntervals` 或 `lastIntervals` 取 1 到 20,001 的 JSON 整数。两者互斥，均省略时返回原有结果。下例为查询参数，场景需要已有同名视图。

```json
{"name":"Europe","lastIntervals":2,"minimumDurationNs":"600000000000","includeTransitions":true}
```

- [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) 提供按首尾数量和时长筛选的能力。本项目约定先确定完整区间，再应用包含边界的时长条件，最后逐轨取前或后 N 段。上限允许 20,000 个来源窗口及其最多 20,001 个空档。超过实际命中数时保留全部命中，空轨返回空数组。
- `intervalReport.ordinalSelection` 中的 `sources` 与完整报告的规范来源顺序一致。按有向对象编号和 `contextSha256` 识别来源。原始轨上相接的区间保留各自编号，同一时刻不同轨之间不竞争名额。并集、交集、空档和可选的同时可见轨分别在完整合并结果中取行。隐藏和重复对象的约束轨不会改变成员计数规则。
- `originalCount` 是原行数，`eligibleCount` 是时长命中数。`numbers` 保留原轨从 1 起的编号，即使取末尾也按时间正序。`count`、`totalNs` 仅统计最终选中行。传入时长条件时，`durationSelection` 仍保存截取前的全部时长命中。覆盖判断始终读取完整的 `any` 与 `gaps`。
- 在启用 `access-evidence` 的 `stkcraft_compute_api::timeline::durations` 中，用 `IntervalLimit::new(IntervalEnd::Last, 2)` 构造上例的计数条件。可对单轨有符号 TAI 纳秒边界调用 `limit.select(rows, duration)`。完整重放用 `selected_intervals(bytes, expected_sha256, limit, duration)`，其中 `duration` 为可选的 `DurationFilter`。需保留 `includeTransitions` 明细和独立的文件摘要。已有索引必须与外部传入的条件吻合，重算索引摘要无法使错误行号通过核验。原生时间轴对完整结果本地选择，重放索引可由 Rust 和只读 MCP 生成。

### 保留分界与跨间隔分组

[STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) 描述按间隔长度合并区间的能力。[Connect TimeTool Interval List](https://help.agi.com/stk/SubSystems/connectCmds/Content/cmd_TimeToolIntervalList.htm) 为间隔筛选提供上下限方向。下表是 STKCraft 对分界的约定，未用 STK 实测等号或组合顺序。

| Rust 规则 | 保留分界 | 合并相邻段 |
| --- | --- | --- |
| `KeepAtLeast(t)` | 间隔 ≥ t | 间隔 < t |
| `KeepAtMost(t)` | 间隔 ≤ t | 间隔 > t |

启用 `stkcraft-compute-api` 的 `access-evidence` 后，对每条完整轨调用 `timeline::groups::GapRule::group(rows, duration, limit)`。每行是相对同一历元的两个有符号 TAI 纳秒偏移，区间左闭右开。传入有序、无重叠的正时长区间。空轨合法。超过 20,001 行或存在无效尾段时整轨拒绝。

先按包含边界的时长条件选行，再从命中项取前或后 N 项，最后按上表分组。原编号不连续时始终分开。相接区间的间隔为零。阈值为零时两种规则都保留相接分界，阈值为正时仅第一种规则合并相接段。输出保留从 1 开始的原编号和每处跨越的间隔。每组跨度等于 `selected_ns` 加 `bridged_ns`。前者只统计该轨选中的原区间，后者只统计组内跨越的间隔。空档轨的选中时长仍是空档。计算覆盖率始终用原始分区。

离线执行 `cargo xtask lean --groups at-least <ns> <file> <sha256>`，反向用 `at-most`。阈值是规范十进制无符号整数。可提供 1 至 8 对含转换明细的完整应答及独立取得的 SHA-256，每份至多 32 MiB，来源及派生轨合计最多 128 行。超限整批拒绝。检查 `gapRule`、`outputs[].resultSha256`、来源身份和各轨 `grouping`。命令沿用归档声明的时长和首尾条件。归档未声明条件时保留全部行。通用定理 `Stkcraft.gap_groups` 核对分组规则、有序性、展开还原和跨度分解。逐文件定理从整数端点重算结果，要求实例公理表为空。证明范围不含整个 Rust 实现、物理精度或事件完备性。

#### 通过 Rust 和只读 MCP 取回索引

`timeline.compute` 的两个可选参数对应上表的方向。二选一，传规范十进制字符串，范围为 0 至 `u128::MAX` 纳秒。未传时不生成 `gapGrouping`。下例使用 P2ay Europe 应答中并集前两段之间的间隔作为阈值，要求工程中已有同名视图及相应的锚点。

```json
{"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,"keepGapsAtLeastNs":"5143532409668"}
```

- `keepGapsAtLeastNs` 保留大于等于阈值的分界，`keepGapsAtMostNs` 保留小于等于阈值的分界。小数、符号、前导零、空值、JSON 数字及同时传入两种方向均会被拒绝。
- `intervalReport.gapGrouping` 中的 `sources` 按规范来源排序，用 `fromId`、`toId` 和 `contextSha256` 识别。隐藏轨仍参与计算。`any`、`all`、`gaps` 和可选的 `coincidence` 各自分组。`originalCount` 和 `eligibleCount` 分别表示原行数和时长命中数。空选择保留该轨，`groups` 为空。
- 每组的 `numbers` 指向完整轨的原行。`startOffsetNs`、`endOffsetNs` 相对 `epochTai`。`gapsNs` 按序给出每对组内相邻段的间隔。`selectedNs` 与 `bridgedNs` 在逐组和整轨两个层级分别累计。组间保留的间隔不参与累计。
- `contextSha256` 覆盖规范排序的索引内容，自身除外。包括算法标识 `gap-grouping-tai-v1`、保留条件、筛选顺序、来源集合、可选的同时可见查询、父选择摘要和逐轨结果。即使改变条件后选中相同的行，摘要也能区分请求。摘要只校验一致性，需从可信来源独立取得参照。
- 分组命令可省略转换明细。需要完整重放时传 `includeTransitions: true`，保留去掉协议外层的紧凑结果字节。调用 `stkcraft_compute_api::timeline::durations::checked_grouping(bytes, expected_sha256, params, expected_source_set)`。传入独立保存的应答摘要、原请求参数和预期来源集合摘要。缺少索引、查询不符、原始来源过期或索引与重建结果不同均返回 `None`。只验证已归档结果的 `checked_durations` 也会重建所声明的全部索引，但不判断调用者的请求意图。
- 分组应答以 32 MiB 为限。超限整份拒绝。网页会拒收未经请求的分组。

### 原生时间轴操作

按 **F**，选择筛选面板中的间隔图标。焦点在输入框时，**Alt+PageUp** 保留大于或等于阈值的间隔，**Alt+PageDown** 保留小于或等于阈值的间隔。按 TAI 秒输入，最多九位小数。留空关闭分组，零是有效阈值。**Enter** 一起应用所有字段，**Esc** 恢复上次应用的条件，**Shift+F** 清空三项条件。重算视图也会清空条件。

各轨保留原始片段，虚线表示组内间隔。跨页后 **G** 列仍沿用同一组号。点击组号定位到组内首段中点，悬停可查看原编号范围和两类精确纳秒总量。点击 **#** 列定位到该段中点。起止时刻、边界证据和片段标记都对应原段。片段与间隔图标旁的合计分别对应 `selectedNs` 和 `bridgedNs`。本地操作不改覆盖分区、复制的 CSV 或已保存的视图。

### Web 时间轴分组

在时间轴按 F，将焦点放在输入框中。Alt+PageUp 选择保留大于等于阈值的间隔，Alt+PageDown 选择保留小于等于阈值的间隔。以 TAI 秒输入，最多九位小数。空白关闭分组，零有效。Enter 在本地应用，Esc 取消编辑，Shift+F 清除。虚线只连接同组的原段。点击 G 号定位组内首段的中点，可跨页。点击段号查看该段边界。悬停组号可读到原编号、选中时长与跨越的间隔，单位为纳秒。

页面上方的计算按钮请求完整轨道。需要保存带索引的结果时，先应用筛选，再点击下载旁的计算按钮。后台必须声明所选方向的字符串参数。未支持时请求失败。断线恢复继续原任务。网页端按原任务、场景、来源、父选择和每轨区间重建并比对索引。缺少、多出、过期或内容不符的索引不能替换已核对的结果。

下载始终保留上次接受的完整紧凑 JSON。请从原请求和可信摘要复核文件内容。本地更改筛选或清空面板都不改写文件中的 `gapGrouping`。离线重放、WSS 进度和 HTTPS 取回分别标示。

### 双轨差集与对称差

以 [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) 的两列表 Minus、XOR 为功能参照。一次查询返回两个方向的差集和对称差。共用完整求解、半开区间、来源编号和证据引用是本项目的约定。

1. 用 `timeline.compute` 求解已保存视图，设置 `includeTransitions: true`。在 `intervalReport.sources` 中按 `fromId`、`toId`、`contextSha256` 确认两条来源。隐藏轨参与，显示顺序和名称不定义来源。同一对端点使用不同约束时要核对各自的上下文。
2. 沿用请求，增加 `leftSource`、`rightSource` 和 `expectedSourceSetSha256`。前两项是从 1 开始且互不相同的规范来源位置，最多 8 条。最后一项取自上一步的 `intervalReport.sourceSetSha256`。缺项、越界、缺少转换明细或来源集合改变时拒绝。重新求解后需重新确认两条来源。
3. 读取 `intervalReport.difference`。设 A 为左轨，B 为右轨。`minus` 只含 A 独有的时段，`reverseMinus` 只含 B 独有的时段，`xor` 为两者的并。每轨提供 `windows`、`count` 和十进制字符串 `totalNs`。空结果保留空数组、零计数和零总时长。时长筛选、首尾选择和间隔分组均不改变输入。
4. `startOffsetNs` 和 `stopOffsetNs` 是相对同一 `epochTai` 的整数纳秒，区间左闭右开。先处理同刻全部结束和开始，再取下一段状态。交接时独占的一方可以改变，对称差保持连续。用从 1 开始的 `startChange`、`stopChange` 定位 `intervalReport.transitions.changes`，查看边界及中间变化的全部 `edges`。不要把某条来源的搜索误差直接当成组合区间的误差。

下面的请求只适用于 P2ay Europe 的固定来源集合。其他工程应使用实际返回的来源和摘要。

```json
{"name":"Europe","includeTransitions":true,"anchorId":1,"minimumObjects":2,"leftSource":1,"rightSource":2,"expectedSourceSetSha256":"d30e3d7d0deef6f14ac139eba3079c8e69bff3ad6828125314b4b7ec9f9a48fa"}
```

启用 `stkcraft-compute-api` 的 `access-evidence`。以独立保存的来源集合摘要调用 `timeline::transitions::difference::SourcePair::new(left, right, source_set)`。对已有完整应答调用 `timeline::durations::selected_difference(bytes, expected_sha256, &pair)` 可在本地计算。核验明确请求过差集的应答时用 `checked_difference(bytes, expected_sha256, &params)`，传入原请求和独立保存的紧凑 JSON 字节摘要。已有索引必须与重建值相同，缺失的请求结果不会被自动补齐。证明范围见[形式化方法](formal-methods.md)。

### 原生双轨对比

在原生时间轴固定至少两条已求解分轨，按 **D** 或点击双轨图标。初次打开选择规范来源 #1 和 #2。**Alt+A** 和 **Alt+B** 分别切换两侧，跳过另一侧。只有两条来源时用 **Shift+D** 或交换图标。再次按 **D** 关闭。点组合分轨图标可回到并集、交集、共视和缺口。

- `L` 是分轨色标编号，`#` 是本次求解的规范来源位置，两者可能不同。悬停来源查看方向、约束和完整摘要。隐藏和拖动排序不换来源。增删固定轨、更新场景或重新发布求解会清除对比。
- A − B、B − A、A ⊕ B 取自两轨完整的已检出窗口。宽屏顶部显示完整时长。悬停结果轨头查看完整 TAI 纳秒与差集摘要。F 筛选、首尾选择和分组只改变当前绘图和表格，表内序号沿用原窗口。复制 CSV 仍导出全体固定轨的组合结果。需要差集数据时按上节调用 `timeline.compute`。
- 选择结果轨，点击窗口或表中编号定位。B 展开当前窗口的来源，标明 A、B 与其他轨的事件，轨道数统计所有来源。上下键沿所选轨跳转。边界沿用原始转换时刻，区间结束点不属于该窗口。时间显示的舍入不改变原始纳秒值。

### Web 双轨对比与恢复

1. 先计算包含转换明细的时间轴。至少有两条来源时按 D，或点击工具栏的双轨对比图标。Alt+A、Alt+B 轮换来源，Shift+D 交换方向。输入框和下拉框内保留原有按键功能。
2. 选择器的 # 编号对应规范来源清单。悬停可查看原轨道号、方向、约束及求解摘要。即使两个端点相同，也要核对约束和摘要。排序、隐藏、独显与筛选不会改变来源身份。双轨对比时三条结果轨替换集合轨，下方的并集与同时可见统计仍覆盖全部来源。
3. 顶部显示完整差集的时长，悬停显示 TAI 纳秒。F 打开筛选。结果表沿用原窗口编号，筛选或分组不改写完整窗口。点选窗口后按 B 查看来源。加减号分别表示进入和离开，A、B 标记对应操作数。其余轨的同时变化保留在证据里。
4. “归档”表示有序差集和已接收的差集摘要一致。“本地”表示当前选择只在浏览器中投影。下载始终返回验收时的完整 JSON，悬停下载图标可看原始 A、B。需要新选择的文件时，显式点击计算依据旁的索引按钮。普通计算仍请求完整结果，未提交的本地选择随成功发布清除。
5. 恢复只核对原会话、请求、修订和来源，不自动重提。作业进行中或待恢复时锁定来源。请求与差集不符或原始证据校验失败时保留上一份已验收结果。新场景或视图替换旧内容时清除旧对比。浏览器离线重放与 Rust 客户端 HTTPS/WSS 回环分别验收，未验证浏览器双向 TLS 重连或跨重启恢复。

### 固定时间偏移与排程

[STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) 的 Fixed Time Offset 以参考区间列表为输入。[Connect Interval List](https://help.agi.com/stk/SubSystems/connectCmds/Content/cmd_TimeToolIntervalList.htm) 按 Connect 时间单位解释偏移。本项目另行规定显式 TAI 纳秒、方向、裁剪和证据字段。排程不能直接用于判定平移后仍有访问。

1. 先按原视图调用 `timeline.compute`，启用 `includeTransitions`。核对 `intervalReport.sources` 中的端点和上下文摘要，保存从 1 开始的来源号和 `sourceSetSha256`。隐藏轨也计入，显示顺序不能用作来源号。
2. 保持原参数，增加 `offsetSource`、`expectedSourceSetSha256` 和有符号十进制字符串 `timeOffsetNs`。正数延后，负数提前。零写作 `"0"`。拒绝加号、前导零、负零、非整数、越界和来源变化。任一端点加法超出 i128 时整次失败。与双轨差集同查时共用来源摘要。时长筛选、首尾选择、分组和差集均不改写偏移输入。
3. `intervalReport.fixedTimeOffset` 逐行记录原区间号、原转换号、相对 `epochTai` 的平移边界和裁剪状态。对原区间 [a,b) 加 d 后取与原分析域 [L,H) 的交。若 b+d ≤ L 或 a+d ≥ H，保留原因和空的 `window`。其余窗口以 `clippedStart`、`clippedStop` 或 `inside` 区分。仅非空窗口计入 `count` 和 `totalNs`。不外推，不拼接相接的原窗口。

以下是 P2bs Europe 的原请求。位移由首段起点推导，使起点在域前 1 ns。此数值仅用于边界核验。该请求保留 6 段，合计 3633679504394 ns。其他项目请取自己的来源摘要。

```json
{"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,"offsetSource":1,"timeOffsetNs":"-49065124969483","expectedSourceSetSha256":"d30e3d7d0deef6f14ac139eba3079c8e69bff3ad6828125314b4b7ec9f9a48fa"}
```

Rust 调用方启用 `stkcraft-compute-api` 的 `access-evidence`。使用 `timeline::transitions::offset::TimeOffset::new` 构建查询，交给 `timeline::durations::selected_time_offset` 从原件推导。用 `checked_time_offset` 复核已声明的排程，提供未修改的应答字节、独立保存的 SHA-256 和原请求参数。只读 MCP 可调用同一命令。

#### Rust 类型化排程行

用 `timeline::durations::checked_schedule(bytes, result_sha256, params)` 复核应答中声明的排程，或用 `selected_schedule(bytes, result_sha256, &query)` 从父归档做本地投影。已有排程与查询冲突时拒绝投影。实时计算时调用 `report.transitions.schedule(&query, &report.source_set_sha256)`，来源集合摘要必须取自已经核验的报告，不能用请求中的值代替。

- `Schedule::track_index` 接收按显示顺序排列的全部已核验上下文摘要和原始窗口数，包含隐藏轨和空轨。返回位置从 0 开始。缺轨、身份重复或计数过期都会导致绑定失败。规范来源号、行号和转换号仍从 1 开始。
- `ScheduleRow.original` 保留起止两个边界。用 `change` 回查原事件，用 `minutes` 回到求解器的原始时刻，用 `offset_ns` 核对 TAI 纳秒。舍入到纳秒可能损失原始浮点值。
- `shifted` 表示裁剪前的两个边界。`status` 区分域内、两种裁剪方向和两种排除方向。仅保留的行具有 `retained` 区间，其中 `start_ns`、`stop_ns` 和 `width_ns` 分别表示起点、终点和时长。空轨返回有效的空排程。校验失败返回 `None`。


#### 原生时间轴排程

固定已计算的访问轨，或重新计算已保存的时间轴视图。按 `T` 打开或关闭排程。初始查询取来源 #1、偏移 0。`L` 表示固定轨编号，`#` 表示来源在规范集合中的序号。悬停可核对端点和摘要。

- `Alt+T` 按上次生效的偏移切换来源。输入 Δt，单位为 TAI 纳秒，按 Enter 或点勾应用。原生输入框允许正整数前带加号，提交前会规范化。输入被拒绝时保留上次有效结果。
- `Alt+J` 和 `Alt+K` 逐行查看原窗口，包括越界行。`Alt+I` 和 `Alt+O` 回到原起点和终点，`Shift+T` 跳至保留段起点。点击空心片段会选中对应行并定位到片段中点。所有定位与三维视图共用时钟。
- 只读排程轨与原轨共用标尺。悬停可查原边界、平移边界、裁剪或排除原因。排程不计入访问统计、吸附目标或 CSV。重排、隐藏和筛选保留来源，独显时隐藏排程。增删固定轨、替换求解视图或修改场景后，原排程失效。排程不写入工程文件。

#### Web 时间轴排程

求解结果通过核验且包含转换时，在工作区按 `T` 或点击排程图标。空心轨位于地球视图下方的原时间轴中，随轨道列表滚动，共用 TAI 游标。`Alt+T` 按规范顺序切换来源。输入纳秒数后按 Enter 在本地预览。逐行浏览与边界定位快捷键同原生版。悬停空心片段可查看原始、平移及保留边界。越界行仍可回查原始端点。

检查器中“计算依据”旁的计算按钮会提交上次生效的偏移、来源集合摘要及当前筛选或双轨对比参数。顶栏常规计算请求完整视图。任务待定时锁定排程来源和偏移，重连沿用原请求。符号、来源或快照变化，索引缺失或未经请求，都不能替换已验收结果。下载始终返回最近核验通过的后台原件及其中的索引，本地预览不修改原件。


### 区间列表跨度和极值

在 `timeline.compute` 的参数中同时启用 `includeTransitions` 和 `includeIntervalExtrema`。返回的 `intervalReport.intervalExtrema` 按来源规范顺序提供 `sources`，另含 `any`、`all`、`gaps` 和存在时的 `coincidence`。按方向、对象 ID 和上下文摘要识别来源。其他筛选、分组、差集和偏移可同时请求，不改变这里的完整列表。省略新开关可保留原应答格式。

- `span` 从第一段起点延伸至末段终点，`span.durationNs = totalNs + interiorGapNs`。只累计相邻段之间的空隙，排除列表外两侧的时间。端点相对 `epochTai`，采用左闭右开的 TAI 纳秒区间，纳秒量按十进制字符串保存。
- `longest`、`shortest` 各保留原始编号、起止偏移和时长。编号从 1 起，并列取首个。空列表中两者、`span` 及 `interiorGapNs` 均为 `null`，计数和总时长为零。无效、逆序或重叠输入整批拒绝。首尾相接的两行保留各自编号。
- 启用 `stkcraft-compute-api` 的 `access-evidence` 后，可调用 `timeline::transitions::extrema::IntervalSummary::from_intervals` 处理同一历元的整数端点。对归档调用 `timeline::durations::checked_interval_extrema`，传入原始字节、独立保存的 SHA-256 和原请求参数。自报摘要不能替代外部固定值。
- 在桌面和 Web 的窗口数上悬停可看完整列表。当前筛选的段数和时长仍在表头。网页只在后台声明两个布尔参数时自动请求索引，收到缺失、额外或复算不一致的索引时保留上一次有效结果。对不含该索引的旧应答可用已核对的完整端点在本机生成提示。
- `cargo xtask lean --extrema <file> <sha256>` 可核验旧归档的完整列表。带索引的应答会在 `--timeline` 或匹配的 `--groups` 检查中自动加入极值。核验范围见 `formula.evidence.timelineAudit.intervalExtrema`。跨度含空隙，不能作为连续可见时间。并列规则、空列表约定和编号为本项目定义。参阅 [STK 13.1 Time Tool](https://help.agi.com/stk/13.1.0/Content/stk/timeTool.htm) 的区间列表选取功能。

### 共用工作区

`stkcraft_render::workspace::Layout` 统一管理三个辅助窗口的开关、推荐尺寸和位置。命令为 `ui.window.tree`、`ui.window.time`、`ui.window.tools`、`ui.window.height` 和 `ui.window.focus`。三维场景占满客户区。拖动标题栏移动窗口，不改变相机或时间游标。聚焦后按 Esc 还原。网页标题栏还支持方向键细调和 Home 复位。位置仅保存在会话内，不写入工程。

原生 egui 和只读 WASM 客户端仍使用各自的控件绑定。打开窗口不增加操作权限。网页画布和地固坐标标记使用同一投影，以短边确定视场。CPU 栅格受像素预算限制，改变窗口尺寸不改变状态样本、单位和时间。

### 共用三维导航

两个宿主都从 `stkcraft_render::workspace::CAMERA_TOOLS` 取按钮顺序和命令。拉近、拉远和复位分别是 `ui.camera.closer`、`ui.camera.further` 和 `ui.camera.home`。语言和 SVG 绑定由宿主呈现，动作交给 `Camera3d::navigate`。三维按钮在聚焦模式隐藏。切换浮窗不会改变视口。

左键拖动绕目标旋转，右键向下拉近、向上拉远，参照 [STK 公开训练的三维操作](https://help.agi.com/stk/13.1.0/Content/training/L1_BuildScenarios.htm)。中键拖动平移视点和旋转中心。场景内 Home 复位，桌面保留当前天体或目标。在网页浮窗标题栏上 Home 仍然复位窗口位置。拖动长度以逻辑像素计，与绘制分辨率无关。右键下拖 80、向上滚动 100 个逻辑像素、3 行或 1 页，均与点击一次拉近使用同一增量。零垂直滚动不缩放。上述灵敏度和中键行为为本项目约定。

取景以短边 45° 为基准。网页用 `EarthViewport::from_fixed` 接收地固平移，拒绝非地球目标、非单位轴变换与地球内部视点。居中的 `new` 和 `with_size` 不沿用惯性平移。三维视图只消费已获得的状态，既不计算可见性，也不改变工程、权限或 TAI 游标。相同投影不保证光照、轨迹、注记、像素密度或远程编辑能力相同。

### 相邻区间之间的正间隙

同时启用 `includeTransitions` 与 `includeGapExtrema`。在 `intervalReport.gapExtrema` 的每条完整列表读取区间数 `intervalCount`、正间隙数 `count`、合计 `totalNs`、最短 `shortest` 和最长 `longest`。仅计算前段终点到后段起点之间的正间隙，排除域首尾。相邻原始行号 `before` 和 `after` 从 1 开始。并列取最早的一对，无正间隙时两项极值均为 null。筛选和排程不改写完整列表。

启用 `access-evidence` 后通过 `timeline::transitions::gap_extrema::GapSummary::from_intervals` 调用。用 `timeline::durations::checked_gap_extrema` 复核原始字节、独立保留的摘要和请求。在显示或下载前复算已声明的索引。用 `cargo xtask lean --gap-extrema <file> <sha256>` 复核固定摘要的父归档。证明仅覆盖整数比较与合计，物理事件发现和 Rust 实现对应性仍待验证。

## 7. 高计算后台与会话响应

计算后台的控制面处理命令、修订、取消和状态，不长时间持有全局 Engine/UI 锁。重任务在有界工作队列执行，持有固定输入；worker 结果经 engine 的修订/来源检查后提交。

本机可先使用后台执行器，并提供受管工作进程以隔离内存压力和异常退出。服务器以同一科学核心执行任务，按工作区隔离会话和私有产物。多核/GPU 加速需要独立正确性验证，不预先承诺跨平台逐位一致或性能提升。

拟议任务状态：Accepted → Planning → PreparingData → Queued → Running → Completed；失败、取消、输入冲突和 worker 中断分别记录。取消请求先进入 CancelRequested，在求解器安全检查点停止后才变为 Cancelled；仅取消订阅或前端播放不取消科学任务。

一次性 CLI 默认等待本机任务完成后退出。远端部署只有在持久任务协议已实现且声明支持时，才提供 detach；不能把会话内的 resourceJobId 当成持久 taskId。

## 8. 仿真显示与科学状态

必须区分后台计算时间、前端播放时间与墙钟时间。科学时间使用系统 TAI 合同；浏览器计时器只推进显示游标，不定义轨道状态。

后台按时间窗口提供所选标准/profile 下有效的星历/姿态消息产物，保留标准规定的对象、time/frame/origin、单位、覆盖、插值与断点语义。task/revision/snapshot 身份随产物引用记录，不作为自造科学字段插入标准消息。前端用共享 Rust 标准读取器建立 f64 内存视图与 GPU 图元，允许在明确区间内作显示插值；不能跨机动、段缺口或来源切换点连线，也不能用显示值生成科学报告、访问结果或新轨道。

跳转到未准备区间时，请求新的视图窗口。播放和相机命令属于本地视图交互；修改对象、传播配置和科学时间范围属于后台场景命令。显示降采样与求解器积分步长是两个独立参数。

远端不为每个屏幕帧重新求解。前端缓冲后可流畅播放，实际延迟、缓冲窗口和传输预算以测量确定。进度和临时视图帧可合并为最新值；最终结果和科学产物必须可重新读取。

默认传送结构化状态和产物，不把持续视频流作为普通显示接口。服务器离屏 PNG/报告渲染可作为独立任务，但不代替客户端 GPU 渲染、拾取和相机交互。

### WGS84 地固运动

Rust 入口为 `engine.mission_snapshot().lla_state(name, minutes)` 和 `lla_track(name, span, sample_seconds)`。起止时间为相对场景历元的 TAI 分钟，传入 `None` 使用场景分析时段。每个样本保留 TAI 时刻，使用 OEM 时还保留插值窗口。序列适用于地球站点、TLE、地球 OEM 以及挂接的传感器。沿用笛卡尔网格，包含首尾时刻，最长七天、最多 10,000 行、最大步长一天。

- 单点调用 `object.subpoint` 并设 `kinematics:true`。序列调用 `report.preview` 并传入 `kind:"lla"`、`target` 和 `sampleSeconds`。将 `stateContext.lla.contextSha256` 作为 `expectedContextSha256` 传给 `report.generate`，上下文不符时在写文件前拒绝。检查 EOP 策略和预报标志。CSV 与 TXT 标明单位、摘要和地球定向信息，完整证据保存在 JSON 中。
- `stateContext.geodetic.method` 区分三条路径。`stored` 原样返回经校验的站点坐标，不做投影。`inverse` 由地固卫星位置反解 WGS84。`kinematic` 另投影地固速度，地面站及其传感器还需先做正变换。`earthRotationRequired` 指此路径是否需要地球自转变换，逐日 EOP 的实际使用和预报状态另见 `dailyEop`。这一组公式仅描述大地坐标计算。
- `longitudeDefined` 为假时，普通请求保留站点录入的经度或返回极轴约定值 0°，运动学请求返回空值。地心和无法确定唯一法线的反解返回错误。报告的 `contextSha256` 现含投影公式证据，旧摘要须重新预览。CSV 和 TXT 的 `# formula=` 注释不改变数据列。
- 在报告面板选择 LLA 并生成预览。五个 SVG 图标切换位置、变化率、速度方向、速率和星下点地心坐标，表格与三条时间轴曲线同步切换。悬停查看数值，点击样本定位。无定义的角度在 JSON 中为 null，导出留空，曲线断开。
- 公开对标范围为 [LLA State](https://help.agi.com/stk/subsystems/dataproviders/Content/html/dataProviders/LLA_State~Vehicle.htm) 和 [Heading](https://help.agi.com/stk/13.1.0/SubSystems/dataProviders/Content/html/dataProviders/Heading.htm)。按 [EPSG 9602](https://epsg.io/9602-method) 采用 WGS84 椭球高。地固速度方向从大地北顺时针量起，仰角相对当地切平面。对象高度处的水平速率与法线垂足在椭球面上的速率分开给出。`centricLatDeg`、`centricLonDeg` 和 `subpointRadiusKm` 描述零椭球高处的法线垂足。未推断姿态、地形、海拔或光行时改正。与 STK 的数值一致性未验证。

## 9. 重连、重试与有效性

事件带 backendId、sessionId、taskId、requestId、scenarioRevision 和单调序号；dataSnapshotId 在确定后附带。前端按最后序号恢复订阅，服务无对应事件历史时返回 resyncRequired，重新获取会话快照和任务/产物状态。

命令提交使用有作用域和保留期的幂等键，避免重连重复创建昂贵任务。网络重试不承诺底层计算 exactly-once；worker 重试保留任务身份并增加 attempt，检查输入和数据版本是否仍可恢复。重连不能自动采用最新目录或重新执行旧编辑命令。

远端任务持久化 JobSpec、状态和不可变产物引用，公布 expiresAt/保留规则。服务重启后无法继续的运行标记 Interrupted，而不是永久显示 Running。恢复计算必须复用兼容输入/检查点或明确重试；找不到旧任务时返回结构化过期/不存在原因。用户可另行固定需要长期保留的项目结果。

## 10. 数据服务的分块与信任

按原件字节分块是高级获取模式，不是本机科学闭环的前置条件。先使用已核验完整原件和有界本地读取/缓存；当磁盘、传输或延迟测量表明确有需要时，再引入精细字节服务。块大小是可配置协议参数，1 MiB 仅为早期示例，不是 CCSDS/NAIF 的科学要求。部分获取模式仍须固定逐块散列和原始顺序；整件散列不能单独验证部分下载块。

签名目录是 STKCraft 分发协议设计，不声称 NAIF 官方已经提供本产品所需的签名/块清单。客户端预置受信根或由用户显式配置，核对签名、目录版本及有效期，防止回滚；旧项目显式固定旧快照与静默回滚是不同操作。密钥轮换与撤销须有独立恢复规则；仅从同一下载地址取得哈希不能建立来源信任。

大型 BSP 可使用完整本地原件、已验证的整件资源缓存，或精确取得的原件字节块。只有第三种模式需要以下分块服务结构。普通 Web 显示可消费后台科学产物，无需先取得原始 BSP：

| 层次 | 内容与使用 |
|---|---|
| 文件 manifest | 原件标识、长度、整件/逐块哈希、来源/许可、版本与格式；先核验块数/偏移/上限 |
| 科学索引 | DAF 段、target/center/frame/type、覆盖、优先顺序及记录目录；与原件摘要绑定，索引不能自行改变段优先级 |
| 有界记录计划 | Type 2/3 依据记录跨度定位；Type 9/13 先取得不等间隔历元/目录，再选足插值邻点。CK/BPC 等各自有类型适配与支持声明，不套用同一时间到字节公式 |
| 只读字节视图 | 将完整原件或已验证块映射到原件偏移；块自身不是独立 BSP，不改写/重新拼造原始科学段 |
| 固定任务工作集 | 将跨段、跨中心和时间扩展所需块纳入租约；超预算明确分窗/拒绝，不无限扩大内存 |

L0 的有界解析/读取端口只消费本地已准备的字节，缺块返回类型化需求。资源服务负责取得数据；不能在同步 `read_at` 中隐藏网络等待，也不为打开一个大内核把整个文件复制进内存。精确记录布局未支持的类型明确拒绝；按需字节读取与科学求值必须联合通过原件一致性测试。

本地服务先利用原件和已验证缓存，再按已允许的源获取缺块。Range 需要核对 206、范围、长度和资源版本，不能意外接收整个大型文件。远端普通块端点则返回精确块，不能与 Range 的响应语义混淆。

用户资料库和基础资源只读；缓存回收只作用于程序自己管理且未固定的数据。活动任务租约、离线包和资源预算必须保证数据不会被中途淘汰。用户可修改的文件句柄不能单独证明内容不可变，读取后必须按相应内容身份验证。

公共 NAIF 数据缓存可以按内容去重；用户私有轨道、项目、上传内核与结果必须按工作区权限隔离，不能因为哈希相同就泄露存在性或跨用户返回。密钥不进入项目、URL、任务参数或日志。公网使用 HTTPS/WSS 并验证会话、Origin 和写入权限；桌面本机通道沿用受控本地身份边界，不自动暴露远端访问。

## 11. 与现有 crate 的接入

| 位置 | 目标改动 |
|---|---|
| L0/L1 科学领域 crate | 保留算法和 resolver，补固定 time/frame/data 上下文与无回退规则 |
| L3 `engine` | 抽出会话、命令和可后台执行的任务，准备屏障与结果提交仍由系统决定 |
| 拟新增 L3 `naif-api` / L4 `naif-data` | 前者为资源控制契约，后者实现 I/O/验证/缓存；低层不反向依赖 |
| L3 `stkcraft-compute-api` | 共享的命令与任务值类型、客户端接口。产物传输尚待实现。 |
| 后台执行器、HTTP/WSS 适配器 | 位于 L4 或 apps；通过受管任务调用 engine，不让 engine 依赖上层实现 |
| `stkcraft-server` 和 L4 `stkcraft-compute-https` | 单工程无图形服务与原生阻塞客户端，使用共享值类型。L4 `stkcraft-compute-web` 提供异步 Rust/WASM 客户端，`stkcraft-web` 是时间轴入口。 |
| `ui-egui` 与 render | 消费 view model/已解析状态，经计算客户端发命令；移出内核目录和获取管理 |
| native、CLI、MCP/control、Web 入口 | 使用统一契约；分别装配平台执行器、身份和客户端 |
| `scenario` 当前 schema/读写 | 增加源绑定/快照引用的显式迁移，不把远端缓存位置写进项目 |

`frames` 不得反向依赖 `ephem`，L0/L1/L2 不得依赖网络/作业 API。核心科学类型位于已有低层模块；控制 DTO 位于 L3，编解码在边界完成。新增 crate 与 app 需要登记 workspace/layer 检查，但不在功能变更中修改共享 CI 工作流。

## 12. 交付顺序与验收

1. 固定本地科学上下文、NAIF 必需数据配置和无静默回退规则。
2. 将目录/资源管理从 render/UI 移入数据服务，建立可在后台执行的任务与 LocalClient；UI 不再持锁执行长任务。
3. 建立 compute-api、无 GUI server 装配和远端适配器；Web 与独立程序调用相同任务。
4. 接入版本化视图块、播放、取消、幂等、事件重连与持久产物。
5. 已验证 Chrome 的同源时间轴。继续验证其他浏览器与部署，按测量需求演进可信字节分块，按类型和预算单独验收离线 Worker。

每步按项目 PATCH/双语 CHANGELOG/质量门规则提交。远端发布、部署和服务资源开通另按现有人工发布规则处理；本文不启动服务、不上传场景、不下载或删除数据。

最低验收包括：

- Web 和独立程序提交相同场景、模型和 snapshot，后台科学结果在已验证容差内一致，前端无独立传播回退。
- 同一后台经 LocalClient、HTTPS、MCP/control 调用时命令语义一致。
- 长任务期间前端和控制面继续响应，取消不等待 UI 锁或整个求解完成。
- 数据准备不足、类型/frame 不支持时，在求解前明确失败。
- 正在播放的旧修订、旧 snapshot、旧 task 结果不能覆盖新场景。
- 显示插值、轨迹抽稀、GPU 精度和相机原点变换不改变后台分析结果。
- 断线重连不重复创建任务；事件缺口触发全量重同步；worker 中断、重试、过期均有明确状态。
- 私有输入/产物、文件路径和会话权限隔离；公共缓存不能泄露私有数据。
- 桌面离线基础配置实际工作；浏览器实际启动、数据准备、CORS、Worker/缓存与断线行为通过测试，不能只凭 wasm crate check 宣称完成。
- 记录队列等待、冷/热准备、计算耗时、传输字节、前端响应、内存/磁盘峰值；性能和 STK parity 在测量前保持 unverified。

## 13. 依据与状态

- [NAIF 内核规范](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html)、[SPK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html)、[Frames](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/frames.html)：数据与科学解释语义。
- [NAIF 使用规则](https://naif.jpl.nasa.gov/naif/rules.html)：原始内核分发与归属；不等于已批准发布资源包。
- [WHATWG Workers](https://html.spec.whatwg.org/multipage/workers.html)：浏览器后台执行和消息边界。
- [WebGPU](https://www.w3.org/TR/webgpu/)：客户端 GPU 渲染能力，非跨硬件结果一致性保证。
- [RFC 6455](https://www.rfc-editor.org/rfc/rfc6455.html)、[HTTP Range](https://www.rfc-editor.org/rfc/rfc9110.html#name-range-requests)：传输基础；任务恢复、幂等和背压由本产品协议额外定义。

`cargo xtask wasm` 检查 render、原生 UI 的 WASM 兼容性与 Web 时间轴编译。浏览器实跑另行记录。UI 内核管理与可变引擎状态仍待拆分。公网部署、持久任务、完整浏览器工作台和 STK 数值精度均待验证。英文对应文本是工程翻译草稿，正式发布前仍需人工审校。

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-23 | minor | 增加 Web 三维工作区与时间轴联动、来源检查及显示范围。 |
| 2026-12-23 | minor | 补充 P2by 共用相机命令、输入单位、地固平移和短边取景。 |
| 2026-12-23 | minor | 记录共用浮窗命令和 P2bx 相邻间隙证据。 |
| 2026-12-23 | minor | P2bw 记录完整区间列表统计、调用和证据范围。 |
| 2026-12-23 | minor | P2bv 补充 Rust 类型化排程、全轨身份核对和原始端点回查。 |
| 2026-12-23 | minor | P2bu 区分地球工作区的本地排程预览、索引任务、重连和原件下载。 |
| 2026-12-23 | minor | P2bt 说明原生排程操作、来源编号及失效条件。 |
| 2026-12-23 | minor | P2bs 说明固定偏移的来源、符号、裁剪、复核方式和证据边界。 |
| 2026-12-23 | minor | P2br 说明网页双轨对比、原件下载与恢复范围。 |
| 2026-12-23 | minor | P2bq 说明原生双轨选择和窗口证据。 |
| 2026-12-23 | minor | P2bp 说明双轨有序来源、证据与重放。 |
| 2026-12-23 | minor | P2bo 说明 Web 分组、原任务恢复及下载核验。 |
| 2026-12-23 | minor | P2bn 说明原生时间轴分组与定位。 |
| 2026-12-23 | minor | P2bm 记录分组请求、索引及独立重放。 |
| 2026-12-23 | minor | P2bl 记录 Rust 间隔分组、分项计时及离线核验。 |
| 2026-12-23 | minor | P2bk 记录 Web 逐轨首尾选择、显式索引请求、原任务恢复及摘要文件名。 |
| 2026-12-23 | minor | P2bj 记录原生逐轨首尾选择、键盘操作和窄屏边界定位。 |
| 2026-12-23 | minor | P2bi 记录首尾计数边界、组合顺序与重放核验。 |
| 2026-12-23 | minor | P2bh 说明网页时长筛选、原始编号及完整下载范围。 |
| 2026-12-23 | minor | P2bg 记录原生时间轴时长筛选、键盘操作、显示范围和重置条件。 |
| 2026-12-23 | minor | 记录时间轴持续时长筛选、原始行号及归档复核。 |
| 2026-12-23 | minor | 记录终态响应编码超限时的恢复行为。 |
| 2026-12-23 | minor | 按原请求字节恢复，保留已核验的时间轴结果。 |
| 2026-12-22 | minor | 记录 WGS84 地固运动、时间轴曲线和可复核的 LLA 导出。 |
| 2026-12-22 | minor | 记录 WSS 观测、序号续订、重同步及兼容轮询。 |
| 2026-12-22 | minor | 增加同源 Rust/WASM 客户端、分层时间轴与断线恢复边界。 |
| 2026-12-22 | minor | 记录单工程 HTTPS 接口、来源脱敏、任务重试和保留规则。 |
| 2026-12-22 | minor | 记录本机计算接口、命令能力与共用的任务限制。 |
| 2026-11-09 | major | 按全库研究校准有效合同，区分目标/代码快照/双端后台/科学验收；偏移证据见 design-realignment |
| 2026-11-09 | major | 科学载荷改以适用蓝皮书消息为准，撤回默认自有二进制状态布局；控制信封和内存/GPU 表示保留实现边界 |
| 2026-11-09 | major | 纳入用户确认的双端统一后台计算方向、NAIF 必需数据服务、显示/科学状态边界和部署/验收合同；实现状态保持 proposed |
