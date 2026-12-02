# R56 · 开口 Cap 的实际端点几何

ED-01 / FX-06，从 `962d0498b` 起。显式 None、Round、Square 现在会改变专业画布上合格线段的真实端点。None 不外延，Round 和 Square 沿线各外延半个描边宽度，方角只出现在 Square。R52 的矩形 Join 轮廓和编辑行为不变。

## 参照与范围

在 1298 × 1029、DPR 2、深色的匿名 Pen 新稿重复 R50。所有编辑在断网后进行。白色 Frame 内画两点水平开路径 `(780,430) → (932,430)` 和另一个斜向开路径 `(595,446) → (715,526)`。两条均为黑色实描边，Weight 24、Center、旋转 0°、Zoom 100%。逐一选 None／Round／Square，斜向再按一次 Undo，逐像素回到 Round。取样前移走鼠标并取消选择。[水平 None](pen/cap-none.png) · [水平 Round](pen/cap-round.png) · [水平 Square](pen/cap-square.png) · [斜向三态与 Undo](pen/pen.ndjson) · [斜向 Square](pen/r56-diagonal-square.png)

**产品范围只到单条直线。** 支持 `Line`、有正尺寸目标框的一个显式 `M/m → L/l`，以及无手柄的两个可编辑锚点。要求显式 Cap、单实色、统一有限正宽、Center 或原本即解析为居中的未指定对齐、无 fill 或 dash。遮罩栈、有背景采样的页面，以及有合成效果／非普通混合的分支继续旧画法。多段、曲线、闭合、未指定 Cap 和其它几何也保持旧画法。没有改 Hit 区、拖放、节点坐标、默认 stroke 或 Jian。

`CanvasStrokeGeometry` 只从原稿和对应场景读取 Cap。它生成一个以已解析起点为原点、以文档单位表示的闭合轮廓。CanvasKit 和 Native Skia 都只作一次抗锯齿填色，均匀缩放不重新 fit 轮廓，避免把半宽的外延挤回节点尺寸。SVG 写出同一个 `d` 和同一个起点，而不是为了对齐画面转成位图。半透明测试在本体和接缝都读到白底上的 `R=127`，没有叠涂。

## 实际路线与边界

| 路线 | 已验与明确保留 |
| --- | --- |
| 专业编辑画布 | Web CanvasKit 和 Native Skia 宿主真实像素，两个方向、两宽和 DPR 1/2。Web 宽窗另经实际 Zoom 菜单在 200% 复测 Square |
| 整页静态 File PNG/SVG | 只在无单选、描边轮廓完全落在直接父级的实填充直角裁剪 Frame 内时加入 Cap。该 Frame 原已决定导出范围，保留同一 PNG 尺寸与 SVG `viewBox`。穿框、无此 Frame、叶子旋转/翻转、单选与单层裁剪不启用新轮廓 |
| 静态 Canvas/Deck Play | 走与 R52 相同的静态编辑器 Play 路径和上面的 Frame 限制。可信 `Ctrl+Enter`、Canvas 或 Deck 的 `1`（100%）、Esc。设备框、运行时覆盖、转场与 MP4 不变 |

OpenPencil 的路径和线段没有 R44 矩形混选的 Cap 控件。Web 用三份只改 Cap 的合成稿通过真实 File Open 验证，选择路径，实际删除后一次撤销恢复源和端点，再 Save 并重开。Native 用现有 `Batch` / `PatchNodeData` 改同一批已保存的 stroke，真实宿主 Undo 一步恢复样稿和像素，再落盘重开。没有新增控件或伪装用户能在 Inspector 改路径 Cap。

## 可复核结果

在各路的两端，`[外延 8 px，外延 10 px 且法向 10 px]` 的覆盖探针为 None `[0,0]`、Round `[255,0]`、Square `[255,255]`。黑色描边叠在白底上用 `255 − R` 记录覆盖，不把浏览器合成图误称为 alpha 源。本体和更远处同时做正负探针。OpenPencil 各次设备相位与 Pen 不同，不声称细微抗锯齿逐像素同版。两个窗口的 DPR 2 基线里，画布、页面 PNG 和 Canvas Play 在三种 Cap 下恒为 `[255,0]`，而 SVG 恒为 `[0,0]`。

- 实际窗口为 1298 × 1029 和 820 × 700，各 DPR 1/2。指针、键路、文件下载与重开回执独立保存。未指定 Cap、闭合、多段、曲线四个对照和基线像素一致，单选实际下载的 PNG / SVG 与基线逐字节一致。[基线](baseline/canvas.ndjson) · [CanvasKit](web/canvas.ndjson) · [Deck](deck/canvas.ndjson) · [双端汇总](metrics.json)
- [宽 2× 基线 Square PNG](baseline/1298-2x-file-square.png) · [宽 2× R56 Square PNG](web/1298-2x-file-square.png) · [窄 1× Round PNG](web/820-1x-file-round.png) · [真实向量文件](web/1298-2x-file-round.svg) · [真实 Zoom 200%](web/1298-2x-zoom200.png) · [实际可编辑下载稿](web/820-2x-saved.op)
- [Native 宽 2× 回执](native/1298-2x.json) · [Native 窄 1× 回执](native/820-1x.json) · [Native 真实 Deck 绘制](native/820-1x-deck-square.png) · [Native 配置文件 writer 的 2× 半透明 PNG](native/file-round-2x.png) · [Native 向量 SVG](native/file-round.svg)。未操作 OS 实窗、文件选择器或读屏，不能把宿主验证当作系统验收。
- R52 的矩形、内孔、原光栅裁剪和 R47 旧裁剪对照保留。R56 负例额外走穿框、效果／遮罩、闭合、曲线和选区 writer。未改默认 stroke、Jian、MP4、底层相机或动态播放。[测试回执](test-results.txt)

## 复跑

从仓根。`BASE_PKG` 和 `BASE_DAEMON` 指向独立 `962d0498b` 的同配置产物。使用项目现有的 Node/Chrome 隔离回放、wasm32 Rust target 和匹配的 wasm-bindgen。Web 测试只修改合成稿的临时副本。

```sh
out="$PWD/target/r56-evidence"
mkdir -p "$out/pkg"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"
OPENPENCIL_R56_REFERENCE=1 node tools/replay-stroke-geometry-pen.mjs "$out/pen"
OPENPENCIL_REPLAY_DAEMON="$BASE_DAEMON" \
  node tools/replay-open-cap-product.mjs "$out/baseline" "$BASE_PKG" observe
OPENPENCIL_R56_BASELINE="$out/baseline" \
  node tools/replay-open-cap-product.mjs "$out/web" "$out/pkg" verify
OPENPENCIL_R56_BASELINE="$out/baseline" OPENPENCIL_R56_PLAY=deck \
  node tools/replay-open-cap-product.mjs "$out/deck" "$out/pkg" verify
OPENPENCIL_R56_SKIA_DIR="$out/skia" cargo test --locked --offline -p op-host-native \
  --features gl-host,bundled-design-fonts --test open_cap_canvas --test stroke_geometry_canvas -- --nocapture
OPENPENCIL_R56_FILE_DIR="$out/native-files" cargo test --locked --offline -p op-render-export \
  --test file_open_cap_outputs --test file_stroke_outputs --test stroke_geometry_routes
node tools/compare-open-cap-receipts.mjs "$out/baseline" "$out/web" "$out/deck" "$out/skia" > "$out/metrics.json"
cargo test --locked --offline -p op-editor-core --lib svg_path_data
cargo test --locked --offline -p op-pen-loader --lib open_segment_cap
OPENPENCIL_R52_FILE=verify OPENPENCIL_R52_PLAY=canvas \
  node tools/replay-stroke-geometry-canvas.mjs "$out/r52" "$out/pkg" verify
cargo test --locked --offline -p op-host-desktop --test svg_leaf_isolation_receipt \
  --test svg_layer_blur_receipt --test svg_blur_shapes_receipt
node tools/replay-mixed-stroke.mjs "$out/r44" "$out/pkg" edges
node tools/replay-mixed-stroke.mjs "$out/r41" "$out/pkg" paint
```
