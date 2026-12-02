# R32 放映镜头实测与实现

匿名 Pen 的两页稿从 Fit 切 100% 和切回 Fit 都有居中减速。切回 Fit 在主要位移区间更慢，值得用两个方向的时长。OpenPencil `1e3cc75d3` 只在真实 Deck 的放映条加了这段镜头插值。稳定画板和 R27 的按钮、翻页键、Home/End、舞台手势不变，没有给翻页、入场或退场补动画。

## 公开 Pen 观察

使用同一台 macOS 26.7.3（25G342）Apple M5 Pro、Chrome 158.0.8127.37 headless、暗色、100% 浏览器缩放。新建匿名空白稿，确认未登录，再离线绘制与 R27 相同的两张 640×420 白板及各自 220×120 可编辑灰块。分别在 1298×1029 和 820×900 CSS 像素、DPR 2 上录制。每个视口 5 对普通缩放、3 对独立 Reduce Motion 检查。没有访问用户 `.pen` 或使用账号。[匿名 Pen Web](https://app.pen.dev/) · [自有可编辑样稿](../r27-presentation/two-slides.op)

用可信 click 的 `Event.timeStamp` 作为 Pen 输入点，用页面 `performance.timeOrigin` 对齐 Chrome screencast 帧时间。下表为五轮中位数。最后的全 DPR 截图提供独立端点。途中 PNG 由 Chrome compositor 下采样，每采样像素约 2.0 或 1.75 CSS px。每段用自身 cast 的起止像素归一化，避免把窄窗 100% 的稳定采样偏差当成过冲。此处的“接近端点”指进入约一颗采样像素的宽度容差，不是动画实际停止或显示器 present。移动中的有效采样本批约 16.67 ms 一次，但含开始、停稳的整段间隔最大约 83–138 ms，不能把没捕到的时刻当成无运动。R27 的 317/383 ms 是另一批的首个变化到最后可区分变化，本表从实际输入起算。[逐帧矩形、可信输入和原始时钟](evidence/geometry.json)

| 公开 Web 普通动效 | 首个中间帧 | 首个达到 50% | 最后可区分中间帧 | 首次接近端点 |
| --- | ---: | ---: | ---: | ---: |
| 宽窗 Fit → 100% | 43.7 ms | 93.7 ms | 343.9 ms | 360.5 ms |
| 宽窗 100% → Fit | 43.9 ms | 110.6 ms | 343.9 ms | 360.6 ms |
| 窄窗 Fit → 100% | 43.8 ms | 93.8 ms | 293.2 ms | 309.8 ms |
| 窄窗 100% → Fit | 43.8 ms | 110.5 ms | 377.1 ms | 393.8 ms |

宽窗 Fit 白区 `[40.5,115,1258,914]`，100% `[329,304.5,969,724.5]`。窄窗分别是 `[40,207,779.5,692.5]` 和 `[90,240,730,660]`。以视口中心 `(649,514.5)`／`(410,450)` 为轴，途中相对稳定中心最大 x/y 偏移 1.25/1.0 CSS px（宽）和 1.13/1.13 CSS px（窄），在截图颗粒范围内，未看到独立平移或过冲。当前公开 Web 的 `matchMedia` 已变为 Reduce Motion，但 12 个缩放方向依然采到中间帧，未观察到缩放关闭。与 OS 或 Pen 桌面偏好分开看。[宽窗 Fit](evidence/pen-wide-fit.png) · [去 100% 途中](evidence/pen-wide-to100-mid.png) · [稳定 100%](evidence/pen-wide-100.png) · [回 Fit 途中](evidence/pen-wide-tofit-mid.png) · [窄窗两方向](evidence/shots.json)

另录了入退场和左右翻页。宽窗 Pen 入场是编辑位置到舞台的不同镜头，在进入后约 93 ms 还在扩大，约 443 ms 的取样到达 Fit。Escape 回编辑时白板离开中心测量区域，没拿这组图拟合 Fit 曲线。普通翻页捕到 A/B 两个姿态，没捕到混合中间像素，不能据此否定采样空隙里存在较短变化。[单独入场帧](evidence/pen-wide-enter-separate.png) · [单独退出帧](evidence/pen-wide-escape-separate.png)

## 为什么用这条局部曲线

拟合只用 20 个普通缩放段的 543 个输入后 470 ms 内的像素读数，每段等权。用栅格搜索比较线性、二至五次 ease-out、指数和临界阻尼。仅比较两个方向的四次曲线时，Fit → 100% 是 380 ms、1.88% 归一化 RMSE、最大误差 6.66%，反向是 450 ms、1.77% 和 4.72%。五次分别降到 1.67% 和 1.76%，代价是把拟合尾部扩到 460/540 ms。两方向合拟的最佳四次残差为 3.28%，没有采用。公共输入后的 24/30 ms 拟合偏移包含产品和采样延迟，不当成本地等待、不当成私有 easing。实现从真实输入立刻以 `1-(1-t)^4` 开始，名义 380/450 ms。实测主体是快速后减速，尾部仍有差异，尤以窄窗去 100% 达到像素容差更早。这是实用近似，不是逐帧等价。[候选、参数和残差](evidence/geometry.json)

`SlideshowZoom` 只保留缩放目标和当前途中比例，使用现有 Play 毫秒时钟。同目标键不会把轨道重开，反向在当前比例续接。新的板或视口按这一比例重算原 Fit 和 100% 投影，不平移编辑相机。保留视口端点计算，Web 的视频定位仍读同一相机。Web 只给现有 coalescer 续帧，原生只合并一个唤醒 deadline，绘制终帧后才退休。Reduce Motion 在可绘帧即用端点并消费中间状态，Esc 用原 teardown 回到编辑状态。没有把 authored route、SVG/Shader/遮罩的时间、文件格式或导出时钟接到这条相机轨道。

## 复跑结果

- **CanvasKit Web。** 前后用相同 R27 `.op`、同一 Chrome、DPR 2、同一 CanvasKit 库，`WebGL 2.0 / ANGLE Metal / Apple M5 Pro`。每个版本在两个宽度各跑三轮。基线直接换端点。新版首个中间帧约 27–29 ms，宽窗两个方向首次接近端点约 311／411 ms，窄窗约 211／379 ms。修后宽窗缩小／放大分别 23–24／27–28 次真实桥接提交，窄窗 23–24／28 次。所有缩放段、撤回、翻页、resize、Esc 每个有提交的 rAF 至多一次。计数是 CanvasKit `beginFrame/endFrame`，不是可见 FPS。稳态 Play 与关闭后各 380 ms 观察窗均为 0。初次 Reduce Motion 进场另测到每侧一次额外的 rAF 外提交，`9951635b1` 和修后都可复现，未归因或改写此基线入口。它不在缩放段内，原始观测单独保留。[提交和像素门禁](evidence/gate.json) · [旧版首次进场](evidence/baseline-reduced-enter.json) · [新版首次进场](evidence/fixed-reduced-enter.json)
- **实际交互和像素。** 宽窗 18,750 个编辑区域 RGB 样本在 Esc 后与进入前逐个相同，真实 ArrowRight 改动 285 个，Undo 后全部恢复。窄窗同样。按钮、`1/0`、Tab 后 Enter、116 ms 反向、途中翻页、两方向 viewport resize 都有可信事件与实际渲染。在宽窗 A→B 当刻分别采到 1.580 和 1.641 倍的相邻画板，两页未混合，缩放进度不中断。Chrome 减弱动效初始偏好下不出现中间缩放，途中打开后显示目标，恢复正常偏好也不补播旧轨道。缩放前后的稳定矩形、内容取点与基线相同，Escape 返回 `Canvas` 焦点，文件在 Play 前后版本、hash 与修改时间不变。[Web 宽窗 Fit](evidence/web-wide-fit.png) · [途中](evidence/web-wide-to100-mid.png) · [100%](evidence/web-wide-100.png) · [宽窄图索引](evidence/shots.json) · [回到编辑器](evidence/web-editor-returned.png)
- **保存和原型。** 用固定版重复 R27 的 File → Save，只有自有副本序列化，原稿哈希不变。新 daemon 打开已保存的同一副本，放映两页再 Esc 无二次写入。同一个新版 Wasm 的 R15 真浏览器三轮重播、A→B、B 稳定、B→A、退出通过，保留样稿 authored 800 ms、SVG/Shader/遮罩与状态恢复。R15 旧门禁和 FX-06 严格 MP4 像素测试未改。[保存与重开回执](evidence/receipts.json) · [R15 检查](evidence/r15-verified.json)
- **原生 Skia 与 OS。** 对 R27 稿走真实 `WidgetHostNative` 按钮/键路和 2x Skia raster，断言四边和灰块像素。预热编辑缩略图后验证 95 ms 宽／窄中间帧、换页时反转、逾期仍画准确终帧及其后无相机唤醒、Reduce Motion、Esc、恢复选区/相机及 Undo。宿主时刻由测试注入，不是原生 FPS 或显示器计时。测试时 macOS 锁屏，没有物理键鼠、原生实窗、OS 全屏或 Windows 实测。[Skia 宽窗途中](evidence/skia-wide-in-flight.png) · [变窄途中](evidence/skia-narrow-resized-in-flight.png) · [B 页反向](evidence/skia-reverse-on-b.png)

五个相关 Rust 库 5,875 通过、8 忽略、1 失败。失败是原生编辑态图层右键不应刷新布局缓存的用例，在干净 `9951635b1` 上单跑同样失败，不经过放映。本次没有修图层路径。R27／R32 两个 Skia 集成通过，额外的导出单元和 native 播放／Shader 对照共 81 通过、4 忽略，未重跑 FX-06 浏览器 MP4 对照。格式、800 行和 widget 边界通过。[测试结果](evidence/tests.txt)

浏览器实测先构建了修订工作树，随后从 `1e3cc75d3` 重建，Wasm 字节完全相同。完整 lossless cast、原始事件和脚本输出在 `/private/tmp/op-r32.U6ghKA/r32-raw.tar.gz`，不含浏览器 profile。不推送、不部署。[复跑命令](README.md) · [构建与文件回执](evidence/receipts.json)
