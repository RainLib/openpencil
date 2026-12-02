# R64 · Inspector 可编辑直线端点

基线 `209f9762a`。专业设计画布中的单选 `Line` 和 R56 单段开 `Path` 现在有可点、可用键盘的 Cap。None、Round、Square 分别绘制平头、圆头、方头。没写过 Cap 的源显示 Default，不把旧渲染默认值写成显式 None。只改一条 stroke 的 `cap`，选原值不新增 Undo。撤销可回到原样，包括恢复缺失的键。

## 匿名 Pen 对照

使用 `tools/replay-stroke-geometry-pen.mjs` 建立全新匿名草稿，先断网再写入。白色 Frame 中用 Pen 画一个水平两点开路径和一个斜向两点开路径，黑色 Width 24、Center、100% 缩放。可见 Primitives 菜单没有单独的 Line 项，本次参照的“单线”是由 Pen 画成的开路径，不是对 Pen 内部 Line 类型的推断。

| 参照视口 | Pen Cap 触发器的 CSS `x,y,w,h` | OpenPencil 相同宽度 |
| --- | --- | --- |
| 1298 × 1029，2× | `1169.5,703,78.5,24` | `1171.5,509,78.5,24` |
| 820 × 700，2× | `691.5,462,78.5,24`，滚入可视区后 | `693.5,509,78.5,24`，滚动前 |

Pen 有独立的 Join/Cap 双列和下方的 Style。Cap 的三项都是真实的列表项，行高 28 pt，当前图标和选中标记随值变化。实测 Width → Tab Join → Tab Cap，Space 开菜单，Home/↓ 导航，Enter 提交，Esc 退回 Cap，菜单开着时 Tab 前进到 Style。无选择或删去唯一描边后不见 Cap。两条开路径值不同时和开路径混矩形时，Pen 实测显示 Mixed，不承诺这里覆盖这些组合。

OpenPencil 把单选 Cap 放在现有 Stroke 标题行的空槽，保留原有 Width、颜色、齿轮、后续 Effects 和滚动布局。图标按钮为 78.5 × 24 pt，菜单为 126 × 92 pt，三项均为 28 pt 高。单段只增加一个真实 Cap 控件，因此键路是 Width → Cap，菜单中 Shift+Tab 会关闭并退回 Width。没有加假 Join 或 Style，也没有加菜单动画。两宽的原始测量、键路和焦点在 [metrics.json](metrics.json)，可比截图见 [Pen 宽](pen-1298.png)、[Pen 窄](pen-820.png)、[Web 宽](web-1298.png)、[Web 窄](web-820.png)、[Skia 宽](skia-1298.png)、[Skia 窄](skia-820.png)。这不是整段 Inspector 的视觉 1:1。

## 实际支持和证据

- 单选必须符合 R56 的真实专业画布分支。单实色、有限正统一宽、居中描边，不带填充或虚线。路径为一段可解析的直线 SVG `M/m → L/l`，或恰好两个无手柄的编辑锚点。使用已解析尺寸和共同的轮廓可用性检查。闭合、曲线、多段、逐边宽、非居中、遮罩栈、效果或非普通合成链、背景取样等继续旧画法，不增加编辑承诺。仅有未指定 Cap 时可主动选一项。
- Web 走真实 Chrome CanvasKit 宿主的可信鼠标、键盘和 File。Width Tab、Space、选项箭头、Esc、菜单开着时 Shift+Tab、Enter 和点 Square 均有截图或焦点回执。窄窗另实滚动并启用 `prefers-reduced-motion: reduce`。Native 在真正的 Skia 光栅画面上走 `WidgetHostNative` 的点击、键路和 AccessKit，同样在两宽复验，窄窗传入宿主减弱动效。没有用到 macOS 窗口、屏幕阅读器、系统输入法或系统文件面板。
- 两端在选区还在时，Round 刚提交的首端点读到外延/角点覆盖 `[255,0]`。无选区叠加时，None/Round/Square 的端点分别为 `[0,0]`、`[255,0]`、`[255,255]`。由白底实际画面取 `255 − R`，不是读取真实透明 alpha，不声称 Pen 与两端的 AA 逐像素相同。未改的另一条线和四个负对照保持像素。一次 Undo 和一次 Redo 精确返回上一种和下一种。真实保存的 [Web .op](web-authored.op) 只改变两条线的 Cap，未指定键经一次 Undo 恢复缺失。新 Chrome profile 经真实 File Open、全新 Native 宿主读磁盘文件后重开，像素和 Square 控件状态保持，历史为空。
- 无选区、两条开路径混选、闭合、多段、曲线均没有新控件。R44 矩形目标参与的混选 Width → Join → Cap 和批处理两宽复跑通过。R56 的整页 PNG/SVG、局部旧输出和静态 Play 另验。25 件与原始 R56 File 回执逐字节一致，另有两宽的四件 R64 实际下载与相应 R56 Square 输出逐字节一致。整页输出仍要求旧 R56 的直接父 Frame 条件和完整包含，不扩大选区输出或改变 File 默认。没有改 MP4、时钟、场景数据格式、Jian 或其他工作台区域。

## 复跑

在仓库根目录，以现有缓存路径为例。Chrome 使用临时 profile 和受控文件，Native 不打开系统窗口。

```sh
out="$PWD/target/r64-open-cap-inspector-receipts"
mkdir -p "$out/pkg"
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
OPENPENCIL_R56_REFERENCE=1 OPENPENCIL_R64_REFERENCE=1 \
  node tools/replay-stroke-geometry-pen.mjs "$out/pen-inspector"
cargo test --locked --offline -p op-pen-loader --lib open_segment_cap
OPENPENCIL_R64_SKIA_DIR="$out/skia" OPENPENCIL_R56_SKIA_DIR="$out/skia-r56" \
  OPENPENCIL_R44_SKIA_DIR="$out/skia-r44" \
  cargo test --locked --offline -p op-host-native --features gl-host,bundled-design-fonts \
  --test open_cap_canvas --test stroke_geometry_canvas --test mixed_typography_workspace -- --nocapture
OPENPENCIL_R56_FILE_DIR="$out/native-files" cargo test --locked --offline -p op-render-export \
  --test file_open_cap_outputs --test file_stroke_outputs --test stroke_geometry_routes
cargo build --locked --offline -p op-host-web-server
export OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server"
export CARGO_TARGET_DIR="$PWD/target/fx04-wasm"
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/op_host_web.wasm"
bash tools/stage-web-assets.sh "$out/pkg/assets"
OPENPENCIL_R56_DPR=2 node tools/replay-open-cap-product.mjs "$out/web" "$out/pkg" inspector
OPENPENCIL_R56_DPR=2 OPENPENCIL_R64_AUTHORED_DIR="$out/web" \
  node tools/replay-open-cap-product.mjs "$out/web-cold" "$out/pkg" inspector-reopen
node tools/replay-open-cap-product.mjs "$out/web-r56" "$out/pkg" verify
OPENPENCIL_R56_DPR=2 OPENPENCIL_R56_PLAY=deck \
  node tools/replay-open-cap-product.mjs "$out/web-r56-deck" "$out/pkg" verify
node tools/replay-mixed-stroke.mjs "$out/web-r44" "$out/pkg" edges
```

17 项 Rust 测试通过。12 次真实浏览器产品回放通过，分为 R64 编辑 2 次、全新 profile 重开 2 次、R56 Canvas 4 次和 Deck 2 次、R44 混选 2 次。完整日志、原始 PNG/SVG、合成稿和桌面宿主回执见本工作树的 `target/r64-open-cap-inspector-receipts`。浏览器为 Chrome 158.0.8127.37，Native 为 macOS 26.7.3 (25G342) arm64，两端同一工作树和 fixture。未测试触屏、读屏语音、其它浏览器或系统、任意复杂路径、未支持混选的可编辑行为，且未重跑独立 MP4 门禁。
