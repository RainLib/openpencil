# R24 编辑态玻璃拖动的提交尾部

本轮保留生产路径。R19 修的是到达编辑器后被整数采样吞掉的点。R24 在已合流的 `07b739fa4` 上看到另一类缺口。在不改玻璃成本、不改浏览器时钟的情况下，只挪动真实拖动输入到 Chromium 帧周期的不同位置，就能反复看到或避开跨两拍的 CanvasKit 提交。在缺口处，Chromium 可以运行 `BeginMainFrame`，但尚未给编辑器一笔拖动输入，应用也没有一笔待执行的重绘。随后的相邻输入可能共用同一笔已有的 rAF 请求，实际提交最新位置。

## 方法与范围

- 使用 R19 原样 [pen-dev-mask-export.op](../../../crates/op-render-export/tests/fixtures/pen-dev-mask-export.op)（SHA-256 `278985a7412547492a6e86635fbf9b200706ea800b360bff48cddb193817456c`），正常离线 release CanvasKit `mount_ck`、1298×1029 CSS、DPR 2（2596×2058）、暗色。每轮是真实浏览器可信左键按住、120 个 0.9 CSS px 水平移动、松开。只有载入测试样稿是合成 drop。复用 R19 监听器观察 Wasm handler 和真实的玻璃纹理桥接，不打开每帧调用栈或同步读回。
- macOS 26.7.3（25G342）、Apple M5 Pro、Chrome 158.0.8127.37 独立 headless profile、GPU WebGL2／ANGLE Metal、接通电源。锁屏，没有测 OS 实窗。不同测量腿串行。遇其他 headless Chrome 时等待，检测到手势重叠就留档并排除，不停止其他进程。只在手势前后采样，不能保证期间没有短暂竞争、后台原生 GPU 活动、热状态或频率变化。
- `free` 保留 R11 的开环 60 Hz 输入，另有 `early`（目标 +2.5 ms）、`late`（+12.5 ms）和 `sweep`（120 步扫过一周期，约多一个 16.67 ms 的节拍）。驱动从实际 rAF 样本拟合时间网格，只在宿主安排 CDP 发送时刻，没有给 `Input.dispatchMouseEvent` 写时间戳，也没有接管 Chrome BeginFrame。入相以 Chromium 实际产生的 `ORIGINAL` 与最近实录 `Scheduler::BeginFrame.frame_time_us` 的差为准。是相位带实验，不是锁到某个微秒，也不把扫相位当作与固定节拍完全等速。
- Trace 腿只开 input、latencyInfo、benchmark、cc、viz、graphics.pipeline、gpu 与时钟标记。用同一实际页面的双 `performance.mark` 将微秒 trace 和 DOM 时钟对齐，十二段两端的偏移差都不超过 0.13 ms。关联保留原始 input ID、main frame ID、surface ID、display ID。不用 CDP 等待时间当输入、渲染或 GPU 耗时。另跑同输入的无 Chromium trace 对照，以及独立启用异步 WebGL2 计时查询的对照。两种吞吐腿都启用了 R11 的独立 rAF 观察，它本身要求页面回调，不等于产品主动请求绘制。验证无输入 idle 时停掉该观察。

## 相位复跑结果

下表只计玻璃位置真的变化的连续提交，不把首次选中和最后松开刷新算作位移帧。`n` 是两两间隔数，合并采用 nearest-rank。每档三次，每次 120 个输入命令。Trace 档实际送达 120 个可信 drag mousemove，plain 有三轮只得到 119 个。`summary.json` 同时保留 R19 口径的全部 bridge 提交间隔、独立 rAF 逻辑时戳与回调实际进入时刻。

| 档位 | 有 trace 位移提交数 × 3 | 有 trace 提交间隔 P95（ms）× 3 | 有 trace 合并 n · P50/P95/P99（ms） | 无 Chromium trace P95（ms）× 3 |
| --- | --- | --- | --- | --- | --- |
| 开环 | 115 / 118 / 118 | 22.1 / 21.2 / 17.3 | 348 · 16.6/21.4/22.6 | 22.3 / 33.8 / 20.0 |
| 固定早相位 | 76 / 62 / 78 | 33.7 / 34.1 / 35.1 | 213 · 33.2/34.5/35.8 | 34.2 / 35.2 / 33.6 |
| 固定晚相位 | 118 / 118 / 118 | 21.6 / 21.7 / 20.2 | 351 · 16.7/21.6/21.8 | 22.0 / 21.7 / 20.3 |
| 扫一周期 | 107 / 104 / 112 | 33.5 / 33.5 / 31.3 | 320 · 17.0/33.4/34.2 | 33.4 / 33.3 / 33.2 |

早档实收相位中位数 **3.82 ms**（352 条找到对应 BeginFrame，另 8 条不补相位），晚档 **13.55 ms**（360 条）。各有 306/352 和 307/360 条在目标的 ±2 ms 内，并非每笔都严锁。扫相位在 0–4、4–8、8–12、12–16、16–约 16.67 ms 分别观测到 75、119、72、81、13 条。无 Chromium trace 腿复现早档长尾、晚档稳定，而未锁相的开环可以自然落到长尾或低尾，所以两条开环的 P95 差不能解释为录 trace 的开销或产品修复。

只算 trace 腿，宽于 25 ms 的位移 rAF 间隔跨过 **174 个逻辑节拍**。诊断计数由 trace 的真实帧时间间隔计算，不假定 sequence ID 连号，不是新性能门禁。

- **166 拍**有实际 `BeginMainFrame`，当拍无可信 held-move 交付，也没有这次拖动的应用 repaint 待执行。下一次真正画出新位置的 arming input 在该 MainFrame 开始后才到 renderer impl。147 拍的 Viz 还给出 `SKIPPED_REASON_NO_DAMAGE`。没有观测到一个已有的拖动 paint 请求被应用调度无故压在这些拍上。
- **135 / 166 拍**在该窗口开始前，上一笔实际目标 surface 的 swap 已 ACK，因此这些缺口不需要前一笔 swap 回压来解释。其它 31 拍全在较慢的 `r03-early`，上一笔 ACK 没赶在窗口开始前。但这些拍同样没有拖动交付。另 8 拍没有可唯一识别的 renderer BeginFrame，不能用上述 166 拍的证据替它们归因。
- 手势进入实际移动区间后，1,416 笔可信移动中 1,244 笔新排重绘、172 笔已有待执行请求、0 笔两者都没有。比如 `r02-early` 的 seq **1594**，以 `BeginMainFrame` 开始为零点，上一笔 swap ACK 在 **−5.812 ms**，下一笔 `MouseMove` ORIGINAL 和 impl 在 **+2.646/+2.699 ms**，main 到 **+18.794 ms** 才处理。它排一笔 rAF；随后一个小数位置不同的移动到同一笔已有请求。seq **1595** 实际玻璃 x 从 797.7 跳到 799.5，跨前一笔位置提交 33.2 ms。原始 trace 以 Chrome input ID `-972636734974688660`、surface 和 display ID 可复核。不需从样本量猜测重绘路径。

### 二级延迟和单轮异常

| 已配对阶段 | early 合并 n · P50/P95/P99（ms） | late 合并 n · P50/P95/P99（ms） |
| --- | --- | --- |
| Chrome ORIGINAL → renderer impl | 360 · 0.057/0.175/0.340 | 360 · 0.047/0.065/0.130 |
| renderer impl → main input（同 input ID） | 360 · 3.456/17.234/18.178 | 360 · 7.147/10.616/11.185 |
| 实际 Wasm move listener | 354 · 0.2/0.4/0.5 | 354 · 0.1/0.2/0.3 |
| 已排 rAF → 对应 callback | 222 · 2.4/4.6/11.6 | 360 · 0.1/0.1/9.1 |
| 真实 bridge 主线程 wall | 216 · 4.7/12.4/12.6 | 354 · 4.3/5.1/5.7 |
| 应用提交 → 配对 Viz receive | 216 · 0.586/7.935/9.650 | 354 · 0.486/0.621/0.706 |
| Viz receive → 对应 swap ACK | 216 · 0.863/1.911/2.272 | 354 · 0.775/0.970/1.143 |

`r03-early` 不丢弃。Bridge 主线程 wall P95 12.6 ms，其中 `endFrame` 前 P95 11.1 ms、`endFrame` 自身 1.8 ms，Chrome `BeginMainFrame` 同线程 CPU P95 10.927 ms。78 笔位移提交里有 61 笔超过自己的逻辑帧 deadline。有 58 个 forked reporter（20 dropped、38 partial），不把它们当 58 笔实际产品画布提交被丢。常见的初始 surface ID 此时不是随后被聚合的 surface，匹配用真实 `STEP_SUBMIT_COMPOSITOR_FRAME.latency_ids` 和 `EventLatency.display_trace_id` 双验，找到了实际 Viz receive / swap。比如 seq 8928 的更新使用后来的 surface，在下一拍 MainFrame 开始 **0.909 ms** 后才 ACK。确认有偏慢的主线程工作和部分延后合成，但没有同段 GPU 计时数据，不能把这轮慢归给 GPU、玻璃特定调用或仪器开销。其它早档在并无这种迟 ACK 的情况下也稳定复现空拍。这一轮按下→第一笔位移提交 95.2 ms，另两轮早档 68.6 / 69.0 ms，含驱动等到目标相位和拖动阈值，不是显示响应。

独立 GPU 腿每档一轮，`EXT_disjoint_timer_query_webgl2` 异步收回的 early/late/sweep 样本 **77/118/115**，无无效或 disjoint，GPU 区间 P50/P95/P99 分别为 **3.969/4.909/5.794**、**3.963/4.855/5.356**、**3.966/5.332/5.516 ms**。该腿早档仍有 34.0 ms 的提交 P95，并没有同幅度的 GPU 时间变化。它与 trace 不是同一批帧，GL 查询不包含 Viz 或 OS 扫描，不能排除硬件队列在别的时刻变长。

## 能看到和不能看到的边界

`InputLatency::MouseMove` 保存 Chrome 注入入口的原始时刻。`LatencyInfo.Flow` 用同一个事件 ID 串浏览器 Mojo、renderer compositor impl、main，能分开测入 impl 前和 Blink 主线程交付前。实际 Wasm listener 记录自己耗时、是否新排 rAF、是否有请求待执行。再以真实 bridge `endFrame` 返回为应用提交端点。Chromium 上游实现也可将 `mousemove` 按 rAF 对齐，这和本轮记录到的相位敏感相符，不靠它推断未捕获的事件。[Chromium 主线程输入队列](https://github.com/chromium/chromium/blob/main/third_party/blink/renderer/platform/widget/input/main_thread_event_queue.cc)

1,244 笔位移提交都能通过真实 `BeginMainFrame`、提交 surface 的 input ID 和 Viz display ID 接到 ACK 与 Chromium 反馈，`r03-early` 则必须处理上述晚挂接。它们证明 compositor 接收和处理了对应内容。GPU 进程 swap slice 是 CPU/等待区间，独立 GL 查询才是该 WebGL 命令区间的设备工作量，两者均不是系统显示。`Display::FrameDisplayed` 是浏览器反馈时间戳。本批全部反馈时间戳不晚于 ACK，且 `CommitPresentedFrameToCA.now_to_display` 只有 0 或 −1。没有对应物理显示器的硬件完成标志，不能从 headless 反馈或 ACK 推导输入到屏幕的时间。[Chromium Viz 反馈处理](https://chromium.googlesource.com/chromium/src/+/HEAD/components/viz/service/display/display.cc) · [反馈标志](https://chromium.googlesource.com/chromium/src/+/HEAD/ui/gfx/presentation_feedback.h)

## 不降级验证与后续

27 段已采纳的手势均实际拖动目标玻璃，留档的选中截图显示 `Backdrop shifted from moving chip` 和文档位置 x=253/y=210。一次 Undo 恢复真实 glass 纹理命令 x=795→903→795（y 恒 630.5）。借色像素 `[80,224,152]`→`[16,34,64]`→原绿，alpha、luminance、玻璃和 SVG 取样保持。在不运行 rAF 观察的 idle 窗口中 27/27 为 0 次应用提交，入场、终点和撤销后的 PNG 均为真正 Chrome 合成截图而非回放层图片。

R15 未改脚本走真实 A 重播、A→B、B 稳定、B→A、退出各三次。A 重播 50/50、50/50、51/51，A→B 同数（另核验其尾段 6/5/6 次真实提交且不重复），B 稳定 83/83、84/84、84/84，返回三次 58/58。比值为应用提交／独立页面 rAF，不是 FPS。保留终帧、绑定状态和 authored 800 ms 校验，各动画时间戳最多一次应用提交，关后 idle 0。未测锁屏系统显示和原生 OS 窗口。

离线 release stage、原始归档重新统计、R15 后验校验、脚本语法、格式、widget 边界和 800 行检查通过。早先另有进程重叠、等待超时的试跑，只保留于归档隔离记录或原始工作目录，未混入数据。合流时从同一归档重新生成的拖动与 Play 摘要均与原记录逐字节相同。[复跑命令](README.md) · [本机原始归档](../../pen-dev-audit/r24-drag-phase/raw-traces.tar.gz) · [可重算汇总](summary.json)

没有依据取消应用合帧、同步多画一次或关掉 Shader。这些操作不能让浏览器尚未交付的输入更早到达，并可能在同一帧重复画。后续在可用的前台窗口用真实 OS 鼠标回放同稿，配对 Chrome 的 input/main/Viz ID，再增加带硬件标志或外部时间基准的显示观测。另对照 `r03-early` 的高 CPU 情形，需在独立一腿用 renderer 主线程 profile 找出 `endFrame` 前多出的工作。此次不改产品、不换引擎、不动原型和静态渲染，不触碰 R18/R22、R21、R23 或 FX-06 门禁。
