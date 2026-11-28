# R111 · Slides 重取景的同钟对照

旧 R73 的 Pen 数据来自浏览器合成帧，OpenPencil 来自绘制桥提交，两列不能直接比用户看到的起动和缓动。这次在两个实际编辑器都用 Chrome `Page.startScreencast` 观察 C 画板。每次抬手以页面实际收到的可信 `mouseup` 时间为零点，同时保留按下、抬手与独立的 DPR 2 两端截图。没有给任一端的渲染器增加计时或试验性变速。 [R73 原始验证](../../pen-dev-audit/r73-slides-camera/README.md)

每端使用三个屏幕尺寸、两个滚轮平移／缩放起点，每个起点尝试三次。Pen 从空白匿名稿真实搭建后离线操作，OpenPencil 使用单独的本地 daemon 打开同份 R69 原件，验证整组手势前后的文件字节和作者数据不变。产品包的实际内容是 `037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0`，取自当时 4310 的 R103–R106。Pen 记录的页面资源是 `page-de931e5f62c3b46b.js`。 [原件与回放驱动](../r69-slides-framing/matrix.mjs) · [逐帧数据](captures) · [复算结果](captures/analysis.json)

17 组无遮挡配对的独立终点截图，C 的四条边最大差 **0.5 CSS px**。竖版第一组的 Pen 离线字体通知挡住 C、B 的上沿。原始帧仍保留，但两端都从该组缓动计算中排除。差出的 63 px 是遮挡，不是镜头终点移动。 [受挡实拍](captures/pen-portrait/near-0-after.png) · [排除记录](captures/occlusions.json)

| CSS 视口，DPR 2 | 有效配对 | 两个起点下，产品到达 25／50／75／90% 较 Pen 的中值差 | 三次曲线的拟合时长 Pen／产品 |
| --- | ---: | --- | ---: |
| 1298 × 1029 | 6 | 近 +5.7～9.4 ms · 远 +8.8～10.7 ms | 233／224 ms |
| 820 × 900 | 6 | 近 +14.3～16.5 ms · 远 +12.9～18.6 ms | 226／228 ms |
| 1044 × 765 竖版画板 | 5 | 近 −1.4～+0.7 ms · 远 +4.5～9.2 ms | 236／226 ms |

进度是把合成帧中四条可见画板边投影到该次起止画面之间，不读取任一应用的内部缩放变量。表中使用相同的三次模型方便比较。分别尝试二至五次模型，Pen 的三组样本均是三次模型误差最低，竖版的产品四次拟合只比三次低约 0.0006。时长和起动估计有相关性，不能据此确认 Pen 的源码公式。窄窗另在两个起点各保持按下约 291～309 ms，释放前的独立截图上两端画板都是 0 px 移动。近 60 Hz 的合成帧数据能量到这一轮窄窗约一帧的差，不能当作物理屏幕上的精准输入延迟。 [拟合与阈值脚本](analyze.mjs) · [独立按住截图坐标](captures/analysis.json)

**结论** 保留当前 225 ms 三次曲线。先比较窄窗点击到首幅有效移动之间的调度，再决定是否调整起动。未更改产品，也没有重定义 R73 的快速切换、Escape 或减弱动效语义。取景中断、已到位图卡重选后的立即 Escape 和真实设备仍应分别验收。

## 重跑

下面展示宽窗。窄窗用 `narrow original`，竖版用 `holdout portrait`，输出分别命名为 `pen-narrow`、`before-narrow` 和 `pen-portrait`、`before-portrait`。浏览器回放不构建 Rust，不操作 4310 上的文档。

```sh
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server"
mkdir -p target/pen-alignment-r111/replay
node docs/testing/r69-slides-framing/pen-reference.mjs target/pen-alignment-r111/replay/pen-wide wide original --r111
node docs/testing/r69-slides-framing/product-replay.mjs target/web-package target/pen-alignment-r111/replay/before-wide wide original before --r111
node docs/testing/r111-slides-easing/analyze.mjs target/pen-alignment-r111/replay wide
node docs/testing/r111-slides-easing/analyze.mjs docs/testing/r111-slides-easing/captures
```

如果回放时有通知覆盖测量区域，应重跑无遮挡样本，或保留原图和理由一起记录该配对排除。产品包更新后，用捕获到的 SHA 区分新旧结果。
