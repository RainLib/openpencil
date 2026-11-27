# R11 交互帧时间与后端决策

同机四份样稿的 CanvasKit 连续拖动提交间隔 P95 为 **33.90–34.40 ms**，同期浏览器 rAF P95 为 **16.70–16.80 ms**。复杂场景的 CPU 绘制和读回更贵，但提交间隙没有随特效负载等比例增长。Native Skia raster 另证实了现有快速交互分支会在活动手势时省略普通 blur，松手稳定后恢复。当前证据支持保留 CanvasKit＋Skia，先分别查编辑手势合帧、Play 的重复提交和效果的 GPU 成本。这里不设发布阈值，也不把 CPU 与 GPU 两端的计时直接相除。

## 固定环境与可编辑样稿

- 产品基线 `971e60f0ffc3310b99d65d2c19fc8584b0fe79e2`，Jian `1963ccb80995acc2a9de7b2810e57a8b54ef29cc`。只加回放和证据，不改产品、样稿、FX-06 门禁或放映接口。Wasm release 和仓内 CanvasKit 通过 loopback 加载。样稿、构建及原版／观察版桥接器散列在原始包 `chrome/environment.json`。
- 2026-11-28 03:24–03:29 CST，macOS 26.7.3（25G342）arm64、Apple M5 Pro、64 GiB、AC 供电。Chrome 158.0.8127.37（`b8c2be851f62f`），GPU compositing 与 rasterization 启用。CanvasKit 自报 GPU surface，真实 WebGL 2 为 ANGLE Metal／Apple M5 Pro，`preserveDrawingBuffer=false`。Node v26.13.0、Rust 1.94.1、wasm-bindgen 0.2.117。共享开发机 1 分钟 load 开始为 13.29、结束为 4.19，未锁定系统负载、热状态或 GPU 频率。
- 暗色 1298×1029 CSS、DPR 2、2596×2058 实际画布。预热每种样稿的三种手势各 30 tick，测量前重开同一副本并等待 editor settle。Idle、pan、drag、zoom 每段 120 tick／60 Hz，三轮样稿顺序正→反→正，Chrome 有约 100 ms 尾部提交窗口。实际编辑器 chrome、面板和画板一起绘制。
- 中键平移从同一点右移 108、下移 22 CSS px，左键在相应可编辑层上右移 108 CSS px。缩放用同一锚点和 Ctrl＋wheel，每 30 tick 中 18 个向内、12 个向外。Native 直接调用宿主对应的 press/move/release 与 pinch，不合成系统 wheel。CDP 的发送和应答仅保留作输入证据，不计入渲染时间。

| 样稿 | 编辑手势与视觉证据 |
| --- | --- |
| [`vector` · editor-ux-pair.op](../fixtures/editor-ux-pair.op) | `square-card`，灰卡和白板锚点分离，拖动后验证原位置与新位置。 |
| [`ordinary-effects` · pen-dev-parity.op](../../../crates/op-render-export/tests/fixtures/pen-dev-parity.op) | `shadow-sample`，保留普通层模糊、外阴影、背景模糊、中文和 SVG。独立核对 nested alpha 内外。 |
| [`glass-masks` · pen-dev-mask-export.op](../../../crates/op-render-export/tests/fixtures/pen-dev-mask-export.op) | 真命中最上方 `motion-glass`。玻璃移走，借来的绿色 `[80,224,152]` 在 doc `[196,219]` 还原为板底 `[16,34,64]`，下层绿色 SVG 不移。另查半 alpha、零 alpha、luminance 外缘和另一玻璃翻色。没有把它当作穿透拖动后方 SVG。 |
| [`routed` · routed_shader_clock.op](../../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op) | Design 实际拖动顶层 `screen-a`，只搬画板，SVG 和 SkSL 随板不变。独立 Play 使用真实重播与 A→B→A 点击。 |

## 各层的样本统计

下表各格为 **n · P50/P95/P99，单位 ms**，合并三轮按 nearest rank `ceil(n*q)` 计算。逐轮 `n` 和分位数见原包 `analysis/per-run.csv`。破折号表示无样本。所有值都可以从 `trace.json` 重算。

### Browser Design

- **rAF** 是页面观察者回调间隔，没承诺内容变化。**目标提交**为真实 CanvasKit bridge `endFrame` / `surface.flush()`，可多于也可少于实际呈现。**Bridge CPU**是 `beginFrame` 到 `endFrame` 的 CPU 时间，包含 host/JS 绘制与提交，不含独立的 GPU 完成/屏幕扫描时钟。
- **入口→提交**配对监听入口之后的首个提交，事件可能共享同次提交，也可能没有新像素。原包另有 DOM `event.timeStamp`、监听入口、驱动间隙和 `endFrame` CPU。合成 PNG 在测量外，来自真实 Chrome capture surface，不是渲染器的录制占位。

| 样稿 | 段 | rAF 间隔 | 目标提交间隔 | Bridge CPU | 监听入口→提交 |
| --- | --- | ---: | ---: | ---: | ---: |
| vector | idle | 378 · 16.70/16.70/16.80 | — | — | — |
| vector | pan | 380 · 16.70/16.80/16.80 | 352 · 16.70/17.60/33.80 | 355 · 1.80/2.70/3.20 | 360 · 2.00/3.00/3.50 |
| vector | drag | 381 · 16.70/16.70/16.80 | 313 · 16.70/33.90/48.20 | 316 · 2.40/3.70/4.70 | 357 · 2.80/19.60/21.70 |
| vector | zoom | 384 · 16.70/16.70/16.80 | 341 · 16.70/18.40/33.80 | 344 · 1.80/2.90/3.60 | 360 · 2.00/4.20/17.40 |
| ordinary-effects | idle | 377 · 16.70/16.80/16.80 | — | — | — |
| ordinary-effects | pan | 380 · 16.70/16.70/16.80 | 340 · 16.80/32.70/33.90 | 343 · 3.30/4.10/4.60 | 359 · 3.50/4.50/6.00 |
| ordinary-effects | drag | 381 · 16.70/16.80/16.80 | 300 · 16.80/34.00/49.70 | 303 · 4.30/5.30/6.20 | 360 · 4.60/21.40/38.10 |
| ordinary-effects | zoom | 383 · 16.70/16.70/16.80 | 356 · 16.60/20.50/20.90 | 359 · 3.40/4.10/5.30 | 360 · 3.60/4.30/6.20 |
| glass-masks | idle | 378 · 16.70/16.70/16.80 | — | — | — |
| glass-masks | pan | 381 · 16.70/16.70/16.80 | 363 · 16.60/21.20/21.60 | 366 · 3.80/4.50/4.90 | 360 · 4.00/4.50/4.90 |
| glass-masks | drag | 380 · 16.70/16.70/16.80 | 283 · 18.80/34.40/49.40 | 286 · 4.40/5.40/6.90 | 356 · 4.70/19.10/24.00 |
| glass-masks | zoom | 383 · 16.70/16.80/16.80 | 357 · 16.60/21.30/21.70 | 360 · 3.40/3.90/4.10 | 360 · 3.50/4.10/4.30 |
| routed | idle | 378 · 16.70/16.70/16.80 | — | — | — |
| routed | pan | 380 · 16.70/16.70/16.80 | 298 · 17.80/33.80/35.90 | 301 · 4.00/4.80/5.70 | 358 · 4.20/8.60/9.90 |
| routed | drag | 380 · 16.70/16.80/16.80 | 303 · 17.10/34.00/50.30 | 306 · 4.10/5.10/6.20 | 360 · 4.40/22.50/41.80 |
| routed | zoom | 381 · 16.70/16.70/16.80 | 354 · 16.70/21.40/21.90 | 357 · 3.40/4.10/4.80 | 360 · 3.60/4.30/7.30 |

四种样稿的 12 段 idle 都没有画布提交。48 段 Design、全部起止探针和 12 次变色读回通过。复杂玻璃的每个活动提交均观察到 11 次纹理层开始和 5 次纹理 Shader 绘制，未见拒绝。缩放提交 P95 为 18.40–21.40 ms。玻璃拖动 Bridge CPU P95 为 5.40 ms，矢量为 3.70 ms，提交 P95 只差 0.50 ms。这条拖动轨迹在真实 DOM 中只有 106–109 个不同整数位置，120 个计划输入不能当成 120 张不同图。产品使用 rAF 合并 `request()`，但剩余尾部间隙不能全归因于调度。Routed 三次平移分别提交 74／122／105 次，报告保留三轮而不选择单次极值。[输入合帧源码](../../../crates/op-host-web/src/repaint_coalescer.rs)

另以 60 tick 的非计时手势抓活动中 PNG。普通模糊外沿 `[28,192]` 在 pan/drag 保持 `[75,55,49]`，zoom 仍有 `[72,54,48]`，未变为纯板底。复杂 case 的五个 SVG、遮罩及玻璃点在三种活动手势都保持各自像素。证据只覆盖采样点，不能保证所有中间帧或任意效果。对应 `chrome-active-final/*/pixels.json`。

### 单次像素响应

每种样稿另跑三次单步中键平移，真实 CanvasKit target 首次变色时读出 1×1 像素。前后另用合成 PNG 验证，读回不混入吞吐段。它包括同步读回的成本，不是 OS input-to-photon。每种只有 3 样本，P95/P99 等于最大值。

| 样稿 | DOM 时间→变色像素读回 | 监听入口→变色像素读回 | 读回本身 |
| --- | --- | ---: | ---: |
| vector | 3 · 14.90/19.60/19.60 | 3 · 3.60/4.60/4.60 | 3 · 1.90/2.00/2.00 |
| ordinary-effects | 3 · 16.90/23.50/23.50 | 3 · 6.10/6.40/6.40 | 3 · 2.30/2.60/2.60 |
| glass-masks | 3 · 20.60/21.70/21.70 | 3 · 8.90/9.90/9.90 | 3 · 4.50/4.90/4.90 |
| routed | 3 · 9.90/23.60/23.60 | 3 · 5.50/6.30/6.30 | 3 · 1.80/2.60/2.60 |

### Browser Play

先独立用真实时钟和真实点击预热 A 重播、B 转场与返回。A 的同一填充点在稳定和重播中由 `[235,87,128]` 到 `[86,163,128]`，SVG 探针由板底到 `[23,50,79]`。B 稳定后罩内 `[230,82,204]`、罩外 `[250,246,239]`，返回 A 对应位置恢复 `[242,246,251]`。三次各测 A 重播、A→B 800 ms 转场期、B 稳定，实际点按 B→A 后截图并退出。实时截图是相位举证，不是严格固定时刻或 FX-06 比较。

| 段 | rAF 间隔 | 目标提交间隔 | Bridge CPU | 监听入口→提交 |
| --- | --- | ---: | ---: | ---: |
| A 重播 | 147 · 16.70/16.70/16.80 | 288 · 10.50/20.20/20.90 | 291 · 0.70/1.60/2.00 | 3 · 18.90/23.00/23.00 |
| A→B | 147 · 16.70/16.80/16.80 | 291 · 10.10/20.20/20.80 | 294 · 0.90/1.90/2.30 | 3 · 11.80/13.40/13.40 |
| B 稳定 | 249 · 16.70/16.80/16.80 | 249 · 16.60/21.00/21.70 | 252 · 0.80/1.60/1.80 | — |

A replay 三轮都是约 0.82 s 内 97 次提交／50 次 rAF 观测，A→B 为 98／50，B 稳定是 84／84。这不能报作 116 FPS。源码同时有直接绘制的 preview pump 和按动画唤醒重新排队的 paint-side coalescer，重复提交与两条路径吻合。本轮没有给每次提交打调用者标签，也没有证明合并它们后可保留终帧、字体请求和输入交付，留给独立的调度改动验证。[Play pump](../../../crates/op-host-web/src/preview_pump.rs) · [paint-side 唤醒](../../../crates/op-host-web/src/widget_host/paint.rs)

### Native Skia raster

同像素尺寸、真实 `WidgetHostNative` 及 Skia CPU raster，不开桌面窗口。直接输入更改 canonical 节点 x/y、相机位移和缩放；pan/zoom/idle 的文档数据不变。按模拟的 60 Hz 时钟**强制每 tick 画一帧**，idle 统计的是显式重画成本，不能同 Browser idle 的 0 次提交对比。源码 release benchmark 1 项通过，覆盖 48 段共 5760 次强制绘制。下表不含文件加载、PNG、像素探针、手势释放或渐进恢复。

| 样稿 | 段 | Skia raster CPU | 宿主输入＋raster CPU |
| --- | --- | ---: | ---: |
| vector | idle | 360 · 1.61/1.85/2.05 | 360 · 1.61/1.85/2.05 |
| vector | pan | 360 · 15.16/18.39/20.32 | 360 · 15.19/18.42/20.37 |
| vector | drag | 360 · 2.47/3.13/4.21 | 360 · 2.49/3.16/4.25 |
| vector | zoom | 360 · 1.66/1.91/2.05 | 360 · 1.67/1.93/2.07 |
| ordinary-effects | idle | 360 · 23.77/25.77/27.50 | 360 · 23.77/25.77/27.50 |
| ordinary-effects | pan | 360 · 15.34/16.50/17.50 | 360 · 15.36/16.54/17.54 |
| ordinary-effects | drag | 360 · 3.40/4.42/25.36 | 360 · 3.44/4.46/25.39 |
| ordinary-effects | zoom | 360 · 2.64/4.08/4.51 | 360 · 2.65/4.11/4.55 |
| glass-masks | idle | 360 · 5.79/6.28/6.77 | 360 · 5.79/6.28/6.77 |
| glass-masks | pan | 360 · 15.24/15.87/17.01 | 360 · 15.26/15.90/17.03 |
| glass-masks | drag | 360 · 6.65/7.12/7.79 | 360 · 6.68/7.16/7.83 |
| glass-masks | zoom | 360 · 6.19/6.72/7.01 | 360 · 6.21/6.75/7.03 |
| routed | idle | 360 · 2.20/2.53/2.74 | 360 · 2.20/2.53/2.74 |
| routed | pan | 360 · 14.97/16.16/19.59 | 360 · 14.99/16.25/19.61 |
| routed | drag | 360 · 3.06/3.53/3.77 | 360 · 3.09/3.56/3.81 |
| routed | zoom | 360 · 2.43/2.84/3.19 | 360 · 2.44/2.86/3.23 |

每次 Native pan 有 1 次 offscreen build、119 次 cache blit、0 次 scroll refresh。CPU raster 上 blit 覆盖宽画布，故简易矢量 pan 也在 15 ms 左右，不能以此判定真实桌面 GPU cache 得失。Zoom 三轮都是 fast viewport、无 pan-cache build/blit。节点 drag 的 viewport-hot 为 0，仍使用单独的 direct-manipulation fast paint。普通效果 forced idle P95 25.77 ms，活动拖动 P95 4.42 ms，并不代表同质量提速。

独立从三轮 Native PNG 按 canonical camera 重取 `[28,192]` 的普通层模糊外沿，pan/drag/zoom 都在活动帧由 `[75,56,49]` 变为板底 `[16,21,34]`，稳定后 pan/drag 为 `[75,56,49]`、zoom 为 `[74,55,49]`。Alpha 内部三个阶段均为 `[159,140,221]`。初版自动活跃锚点在 ordinary drag 被选层后的 Inspector 截掉画板右边，三条 trace 里错误定位到另一个像素。PNG 重采样用 canonical camera 排除该测量假阴性。Native 玻璃、遮罩、SVG、Shader 的列出起止点通过，不能宣称所有活动效果均无降级。[活动模式分支](../../../crates/op-host-native/src/widget_host/host_requests.rs) · [普通效果 LOD](../../../crates/op-editor-ui/src/widgets/canvas_viewport_paint/legacy_layers.rs)

## 证据和未测范围

- [复跑命令](README.md)和[原始 trace 归档](raw-traces.tar.gz)。117 段正常 trace、逐轮分位、构建／GPU 环境、PNG 样本和日志可直接解包。完整 PNG 与日志留在本机 `/private/tmp/op-r11-render.2cs0Fz`。其中 `chrome/glass-masks-drag-1` 有起止与 Inspector 像素证据，`chrome-play/play-warmup` 有动画相位，`native/ordinary-effects-pan-1` 有活动与恢复。Orca 自有测试页捕获 3 次 trusted 中键移动、5 次真实目标提交和前后截图，仅作浏览器交叉校验，未计入 P95。
- macOS 两次均报告 `CGSSessionScreenIsLocked=Yes`。未执行原生活跃窗口、winit/OS 合成、系统扫描、物理鼠标延时或 Windows 流程。也未对没有等内容、同策略的 Pen 样稿做倍数对比，未接触用户已开的 Pen 或原文件。
- 后续先用已授权等价样稿分别打开系统窗口，采集 compositor present 与实际显示。再用独立 Play 复跑验证是否能消除重复提交。若还有瓶颈，使用单独 GPU timer/query 与复杂效果逐项对照，控制缓存/LOD 常量后考虑局部效果执行路径，本轮没有理由替换整个后端。
