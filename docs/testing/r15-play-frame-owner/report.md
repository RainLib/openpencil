# R15 Play 帧提交归因与修复

同一个真实浏览器 rAF 时间戳下，重复提交来自两条不同的 Wasm 调用栈，不是 CanvasKit 自动重绘，也不是显示器提高了帧率。R15 删除直绘的 Preview pump，把自驱动画保留在已有的 repaint coalescer。A 重播、A→B 和 B→A 不再每个 tick 提交两次，原样稿的 SVG、SkSL、遮罩终帧和返回状态保持一致。

## 归因与改动

- 基线 `b5f9c9ba79cffc93984c4a6770c9ca0538470234`。正常 release 用于修前/修后计数。另以同样优化、只在最终 crate 保留名字的 release 追调用栈。两者可执行段不同，没有把名字表套到 stripped 地址。跟随浏览器的真 rAF，按时间戳分组，再关联每次 CanvasKit begin/end。
- 修前同 tick 的重复帧中，一条走 `repaint_coalescer::schedule_frame → mount_ck → CkInner::repaint`，另一条走 `raf_pump::start → preview_pump::runtime::ensure → CkInner::repaint`。继续看调度栈，活动期的下一帧请求从 `WidgetHost::paint_editor` 进入 coalescer。稳定 B 只走 coalescer，其请求来自正常 paint 后对动画 Shader 的检查。[原 R11 观测](../r11-render-performance/report.md)
- `c1113ad00` 移除直绘 Preview pump。既有模式转场、路由转场和 session deadline 仍在**绘制本帧后**请求下一帧，deadline 变空不跳过终帧。没有增加 FPS 上限、延时、draw skip 或 clock 分支。
- 放映入口另有两次短配对，分别落在 Play 按下前后。中间构建的带符号记录把额外提交归到 `tooltip_pump::ensure`，而非 Preview pump。 `446ec0472` 只在 Play 接管、顶部编辑器 tooltip 已不可见时结束／拒绝此回调。按下前的正常编辑器 hover 不变。归因在 `intermediate-deck`。
- “单帧所有者”限于 Play 动画与已隐藏的编辑器顶部。字体、图片、DOM 视频、文件和同步 I/O 的完成路径不变，不把异步完成强制归零，也不声称产品只有一种同步 repaint。

## 对照

macOS 26.7.3（25G342）arm64、Apple M5 Pro、Chrome 158.0.8127.37，CanvasKit GPU WebGL2／ANGLE Metal。1298×1029 CSS、DPR 2（2596×2058）、暗色，两侧同浏览器、CanvasKit 与样稿散列。从仓内 [routed_shader_clock.op](../../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op) 原样开始，真实点击重播和 A→B→A 预热，同一套输入每侧三轮。鼠标、开关和键盘均为浏览器可信输入。仅装载测试副本使用 DataTransfer。这是共享主机，系统负载和频率没有锁定。

下表为三轮各自的 **CanvasKit 提交／页面 rAF 观测**，时长为实际区段的中位毫秒数，含点击交付开销。A→B 主段仍和 R11 一样等待 820 ms，另记约 90 ms 的连续尾窗以捕获首个独立 B 帧，尾窗不计入主段。没有采 compositor present 或屏幕扫描，这些不是可见 FPS。

| 测量段 | 修前三轮 提交／rAF | 修后三轮 提交／rAF | 实际段时长中位数，修前→修后 |
| --- | --- | --- | ---: |
| A 重播 | 98/50、98/50、98/50 | 50/50、50/50、51/51 | 842.7 → 842.4 ms |
| A→B | 98/50、98/50、98/50 | 50/50、50/50、50/50 | 831.1 → 829.1 ms |
| B 稳定 | 83/83、84/84、84/84 | 84/84、84/84、84/84 | 1402.4 → 1402.8 ms |
| B→A | 106/58、106/58、107/59 | 58/58、58/58、58/58 | 969.7 → 958.1 ms |
| 退出动画 | 16/29、15/28、15/28 | 15/28、15/28、15/28 | 468.8 → 461.6 ms |
| 关闭后 idle | 0/18、0/17、0/17 | 0/18、0/18、0/18 | 282.6 → 281.1 ms |

正常 release 修前在重播、去／回各轮均有 48 个重复时间戳，修后均为 0。带符号复跑里，修前重播每轮有 47–48 对，去／回均有 48 对；每一对恰好包含 coalescer 与 direct pump 各一次。修后同区段没有任何来自其它调用者或 rAF 外的提交。最终 deck 的 enter/reopen 各有 10 次按下后提交，均标为 coalescer 且时间戳不重复，编辑态按下前的 tooltip 仍存在。

### 时钟、像素、状态与收停

- 实际桥接 uniform 证实重播 A 从接近零的首采样单调前进。修后三轮重播段末是 812／813／811 ms。去／回中，出场 Shader 冻结在一个采样时间，入场 Shader 用自己的时钟继续。普通 release 首个独立 B 帧从修前 800／800／801 ms 到修后 800／800／802 ms，返回时首个独立 A 帧由 800／800／800 ms 到 805／816／813 ms，均符合 authored 800 ms 后的浏览器采样边界。原包保留首个入场、最后双画面和首个独立采样，不拿名义等待代替时间。
- 实际合成 PNG 中，A 重播初段矢量为 `[23,50,79]`，终段从左侧取样点离开并出现在右侧。A 稳定 Shader `[235,87,128]`。B 终态罩内 `[230,82,204]`、罩外 `[250,246,239]`。两侧三轮对应的选点完全相同。用画中真实按钮返回 A，绑定开关保留，未绑定开关恢复默认。
- 独立验证 `prefers-reduced-motion`。A、B 保持 shader time 0 的 poster，A→B 没有双画面淡化，静止无提交。正常 Play 退出后的观察段也没有画布提交。
- R6 原样[两页 deck](../fixtures/editor-ux-pair.op)中，实际 ArrowRight 前进、鼠标返回。退出后当前矩形可 ArrowRight nudge 和 Meta+Z 撤销。重开仍从第一张开始。Headless Chrome 未获全屏，两侧另用 Orca 实际触发 DOM fullscreen 和 Esc 退出，记录可信 fullscreenchange。静态全屏和退出后的观察段均为 0 次 CanvasKit 提交。这不是原生桌面全屏验收。
- Async 在计时之外。两侧都先验证闲置 0 提交，再放行本机 CJK 字体的真实 XHR。HTTP 200 后、没有编辑输入时各提交 1 次。自生成 .op 副本走真实 file-drop/read/install，3 次提交后可见 35,200 个目标 PNG 像素。独立 DOM 视频的解码计数两侧均从 13 增至 18，静态样稿仍是 0 次桥接提交，退出后视频元素卸载。未用远程媒体或用户文件。

## 复跑与范围

[复跑命令](README.md) · [原始 trace 与样本截图](raw-traces.tar.gz)。`analysis/per-phase.csv` 和 `summary.json` 保留每轮计数、时长、调用者和 Shader 样本，附带符号表及源 Wasm 散列，解包可复核。完整本机证据目录为 `/private/tmp/op-r15-play.ftGabf`。

`cargo test --locked --offline -p op-host-web --features canvaskit --lib` 通过 850 项，包含既有 File、浏览器图层与媒体路径测试。Web release 和 named release 构建、wasm32 基础 Web check、Rust 格式、widget 边界和 800 行检查通过。

只改 CanvasKit Web 帧调度和隐藏编辑器 tooltip。未改引擎、格式、Jian、R9 iframe、R10 File、其它工人的交互或 FX-06 严格门禁，未推送或部署。
