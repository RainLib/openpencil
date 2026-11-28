# R70 · 单段开路径的 Stroke 颜色与宽度

基线 `0fc4ea2ba`，保留 [R67 独立 Cap 行](../editor-open-cap-row-r67/README.md)。支持 R56 绘制的单选 Line 或单段开 Path 时，Stroke 的已有颜色和 Width 现在各占一行。Width 与 Cap 同列，两级行距都是 46 pt，三行输入高度 24 pt。颜色 swatch、Hex 和已有变量入口继续使用原来的动作，不加新的描边属性。在这一范围，绘制、点击、Tab、IME 锚点和滚动使用同一组共享坐标。

## 参考与分段量测

Chrome 158.0.8127.37，在同一次匿名 Pen 新草稿里用 Pen 工具新建水平及对角两锚点 Path，并保留一只普通有填充、Inside 描边的矩形。页面载入后离线再编辑，不启用账户。OpenPencil 使用同类 [合成负控稿](../fixtures/editor-open-stroke-upstream.op)，开路径来自 R56；其中对角节点是文档 Line，Pen 的对照是对角 Path，不是已找到 Pen 原生 Line 控件。两端都测深色 2×、1298 × 1029 和 820 × 700。OpenPencil 另用原 R56 稿跑完整编辑和导出。

| 对照 | 水平路径宽窗 | 水平路径窄窗滚入 | 普通有填充矩形 |
| --- | --- | --- | --- |
| Pen | [画面](pen-wide.png) | [画面](pen-narrow-scrolled.png) | [画面](pen-rectangle.png) |
| CanvasKit | [画面](web-wide.png) | [画面](web-narrow-scrolled.png) | [画面](web-rectangle.png) |
| Native Skia | [画面](skia-wide.png) | [画面](skia-narrow-scrolled.png) | [画面](skia-rectangle.png) |

以下是未滚动的逻辑 y 坐标，两宽相同。Pen 是实际 DOM 区段边界，OpenPencil 是 CanvasKit 实画分隔线与 Native 同一共享组件的 paint probe，通用 Name 与 Position 之间无可见分隔，Position 锚点由共享布局与标题基线确定。把邻近区域并排是为了定位差距，不代表同一组控件或像素等价。完整的打开、滚动、折叠及恢复数据见 [量测](measurements.json)，其中浏览器截图的直线探针只列当前可见分隔线。

| 水平开 Path 区间 | Pen | OpenPencil R67 → R70 | Pen 减 R70 的区间高度 |
| --- | --- | --- | --- |
| 头部及 Position 之前 | 52–239。Header / Create Component 52–124、Context 124–163、Alignment 163–239 | 52–118。Design/Code 52–87，节点名在其下 | +121 |
| Position | 239–345 | 118–220 | +4 |
| Layout / Dimensions | 345–459 | 220–348。Dimensions 的 W/H、Fill/Hug | −14 |
| Appearance / Layer | 459–535 | 348–458。Layer 含已有 Blend / Mask | −34 |
| Fill 至 Stroke 分隔 | 535–574。空 Fill | 458–502。已有 Fill Rule | −5 |
| Stroke 至 Effects | 574–788 | 502–616 → 502–662 | +54 |
| Effects | 788–827 | 616–656 → 662–702 | −1 |
| 其余直至 Export | Code 827–963、Export 963–1069 | Motion 656–766 → 702–812、Interactions 766–840 → 812–886、Export 到 960 → 1006 | 内容不同 |

Stroke 前的分隔仍早 72 pt。由该线到第一行颜色，Pen 37 pt，OpenPencil 32 pt，所以颜色早 77 pt。R67 颜色与 Width 同行还额外少 46 pt，这正是这次补上的内容。没有在 Position、Alignment 或 Context 前加空白来抵消差值。Pen 实点 Context 从 39 展开到 108 pt，下游移动 69 pt，收起即恢复；OpenPencil 的通用开路径 Inspector 没这组，不是换一个 margin 就能等价。对角 **Line** 的通用 Inspector 不画 Path 的 44 pt Fill 区块，故与 Pen 对角 Path 的剩余差额不能外推为 Pen Line 的差额。

| 形状 | Pen 颜色 / Weight / Cap 顶边 | R67 颜色 / Width / Cap | R70 颜色 / Width / Cap | Width、Cap 剩余 |
| --- | --- | --- | --- | --- |
| 水平开 Path | 611 / 657 / 703 | 534 / 534 / 580 | 534 / 580 / 626 | 77 pt |
| 对角 Pen Path / OpenPencil Line | 611 / 657 / 703 | 490 / 490 / 536 | 490 / 536 / 582 | 121 pt（含 44 pt 节点种类差） |

两宽 Width/Cap 均同列 `x=1169.5 / 691.5`，盒宽 78.5 pt。Pen 的颜色行另有 100%、显隐和移除，Weight 左侧是可编辑的 Stroke Position，Cap 左侧是 Join，下一行 Style 在 y749。这些真实邻项没有被替换成假控件，R70 颜色使用可编辑的 163 pt 整块，并保留 OpenPencil 自己的描边设置。Effects 分隔仍提前 126 pt，其中 54 pt 来自 Stroke 组尚未覆盖的内容和其尾部几何。此处没有新增 Join、Position 或虚线渲染能力。

矩形是负控，两端不同产品的前缀 **分隔几何** 均为 `52,124,163,239,345,459,535,611`。Fill 有值后在 Pen 长 76 pt（比空 Fill 多 37），两个产品都从 y611 起进入 Stroke；之后的普通 Stroke、效果与 Export 仍不是全等。对 OpenPencil 的前后版本，矩形的打开、滚动、关闭和重开 **16 份整张 PNG** 均逐字节相同（两引擎 × 两宽 × 四态）。没有把矩形、混选、曲线或多段路径迁到新布局。

宽窗 Pen 实际滚动 38 pt，窄窗 240 pt；真实逐段坐标随之移动。宽窗 OpenPencil 测试内容未溢出，实际滚动为 0，窄窗本次手势分别移动 CanvasKit 120 pt、Skia 180 pt，分隔按各自偏移移动，通用 Design/Code 分隔固定。关闭 Inspector 不再有同一滚动区域，选择一直保留；回顶后关闭再打开，两宽恢复各自原始边界。没有宣称滚动步进或所有披露状态一致。

## 已通过的编辑与负控

- 真 Chrome CanvasKit 和 Native Skia 宿主在两宽通过。R70 通过真实 Hex 键入 `A9234F`、Tab 到 Width 键入 `18`，选中路径中心覆盖探针 `255−R=86`，两次 Undo 分别恢复宽度与颜色。Native 对 Line、Path 都验证，两端 IME 均落在当前行。Chrome 用真实 File Save 校验整个 `pages`，未在测试中直改产品文档。
- R67 Cap 全套回放保持，包括实点与菜单、Space/方向键/Escape、Width Tab、减弱动效、Unset 键缺失与精确 Undo/Redo、不可用形状、保存冷重开。在 820 × 578 未滚动时 Cap 确实不在可交互区，用真实 Width Tab，两端都滚到 `y542–566`，真实滚轮也可再次点开。Native 在底部还实际命中 Effects 加号。R44 两宽 Width → Join → Cap 的混选键路回放通过。
- 280 项 Rust 测试通过（268 属性面板、9 Native 宿主、3 Native 文件导出）。8 次本轮真实产品浏览器配置通过（两宽量测、编辑、全新 profile 冷重开、R44 各二）。17 份 R67 的 Web 下载 `.op`/PNG/SVG、Native 保存 `.op` 和 Native 配置文件 PNG/SVG，与本轮原件逐字节相同。未改引擎、场景、协议、Slides、R65 或 MP4；未重跑 MP4，不声称 OS 窗口、移动触屏或系统读屏通过。Native 样图是实际 Skia raster 宿主，不是 macOS 前台窗口，Chrome 是实际 CanvasKit 的独立无头浏览器。

## 复跑

保留全量原图、输入日志、可编辑保存件和实际导出的本地目录 `target/r70-stroke-upstream-receipts`。`pkg-before` 是实现前在 `0fc4ea2ba` 编的同 CanvasKit 基线；量测和对比使用同一测试夹具与脚本。可对这份旧 bundle 单独重跑 `upstream`。示例复用 R64 已构建的本机服务与静态资源，浏览器和 Native 宿主从所测源码重新构建。

```sh
out="$PWD/target/r70-stroke-upstream-receipts"
r64="$PWD/target/r64-open-cap-inspector-receipts"
mkdir -p "$out/pkg-after"
OPENPENCIL_R56_REFERENCE=1 OPENPENCIL_R70_REFERENCE=1 \
  node tools/replay-stroke-geometry-pen.mjs "$out/pen-final"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
export OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server"
OPENPENCIL_R70_PANEL_DIR="$out/skia-after" OPENPENCIL_R64_SKIA_DIR="$out/skia-edit" \
  OPENPENCIL_R56_SKIA_DIR="$out/skia-r56" OPENPENCIL_R44_SKIA_DIR="$out/skia-r44" \
  cargo test --locked --offline -p op-host-native --features gl-host,bundled-design-fonts \
  --test open_cap_canvas --test mixed_typography_workspace
cargo test --locked --offline -p op-editor-ui --lib property_panel
OPENPENCIL_R56_FILE_DIR="$out/native-files" \
  cargo test --locked --offline -p op-render-export --test file_open_cap_outputs
export CARGO_TARGET_DIR="$PWD/target/fx04-wasm"
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg-after" \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/op_host_web.wasm"
test -e "$out/pkg-after/assets" || ln -s "$r64/pkg/assets" "$out/pkg-after/assets"
export OPENPENCIL_R56_DPR=2
node tools/replay-open-cap-product.mjs "$out/web-after" "$out/pkg-after" upstream
node tools/replay-open-cap-product.mjs "$out/web-edit" "$out/pkg-after" inspector
OPENPENCIL_R64_AUTHORED_DIR="$out/web-edit" \
  node tools/replay-open-cap-product.mjs "$out/web-cold" "$out/pkg-after" inspector-reopen
node tools/replay-mixed-stroke.mjs "$out/web-r44" "$out/pkg-after" edges
```
