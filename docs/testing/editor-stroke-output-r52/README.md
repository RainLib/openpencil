# R52 · 显式 Center Join 的画布、放映和文件出图

ED-01 / FX-06，从 `7b5c04112` 起。专业画布、整活跃页 File PNG、整活跃页 File SVG，以及编辑器 Play 的静态 Canvas 与 Deck，现在使用同一个 Miter / Round / Bevel 轮廓。**只覆盖 R50 验过的直角叶矩形**，且须显式设 Center 和 Join、单一实色描边、统一正宽小于短边，无圆角、虚线、效果或遮罩。没有改变 `.op` 的样式存储，也没有为开放路径 Cap 增加画面效果。

## 入口与边界

| 路线 | 实际调用和变化 |
| --- | --- |
| 专业画布 | `SceneBuildCache` 继续把原稿的 Join 配到 resolved page，由共享矩形 painter 单次 even-odd 抗锯齿画出外角和内孔。轮廓与摆放逻辑都在 `op-pen-loader::CanvasRectStrokes` |
| Web File PNG / 桌面 File PNG | 浏览器真实 File 下载经 `/api/export/raster`，桌面经 `persistence::export_editor_state_to_path`。无单选的 PNG 进入同一个 `render_file_page_png`，复用共享 painter 和原来的 raster bounds、scale、Skia 编码。选单层/画板 PNG、Layers Copy PNG、场景级 PNG API、JPEG/WebP/PDF 继续原入口 |
| Web File SVG / 桌面 File SVG | 两端调用 `serialize_editor_file_svg`。整页把同一轮廓写成一条填色的 `<path fill-rule="evenodd">`，原矩形填充、透明度、变换及 Frame 裁剪仍走原 writer。未引入位图、滤镜或 SVG 裁剪改写。不变更单层 SVG（含 R42 单叶隔离）、既有位图 patch 和复制 SVG |
| 编辑器 Play | Canvas 段和静态 Deck 走 `PresentationHost::paint_editor_play_stage`，在实际会话的原始活跃页快照上按需编译一次轮廓。不改变普通 `PreviewSession::paint_scene`、路由/转场、设备框或已由运行时样式覆盖的帧。MP4、动效出图及基础播放时钟未改 |

新输出不进入带效果的子树或遮罩兄弟栈。有读取背景的效果时，整页保留旧画法，避免把变化传给背景采样。默认/未设 Join、Inside/Outside、零宽与现有非合格描边继续走原 painter。未改 Jian 或 gitlink。

SVG 中的 Join 是可编辑的矢量轮廓，不是 SVG 原生 `stroke` 属性。仍然在 `.op` 中编辑描边宽、色和 Join。

## 像素对照

使用 [同一合成 `.op`](../fixtures/editor-stroke-join-geometry.op)，白色裁剪 Frame 内的 144 × 98 矩形，填充 `#CCC`，黑色 Center 描边 24，旋转 0°。编辑画布和 Play 均为 100% 取样，SVG 由 Chrome 渲染从实际 UI 下载的向量文件。比较的是同一个左上外角 14 × 14 CSS px 内的覆盖总和（`255 − R`），不是不同框架任意截图位置的全帧比较。[匿名 Pen 既有同姿势证据](../editor-stroke-geometry-r50/README.md)只作三种轮廓的参考，不声称与 Pen 的抗锯齿逐像素相同。

下表按 Miter / Round / Bevel 顺序列出 1298 × 1029、DPR 2 的实测值。

| 实测画面/文件 | 集成基线 `7b5c04112` | R52 |
| --- | ---: | ---: |
| 专业 CanvasKit 画布 | 146880 / 114934 / 73452 | 146880 / 114934 / 73452 |
| Actual File PNG 下载 | 146880 / 146880 / 146880 | 146880 / 114937 / 73452 |
| Actual File SVG 下载，经 Chrome 绘制 | 146880 / 146880 / 146880 | 146880 / 114616 / 73428 |
| 实际 Play，Canvas 段 | 114934 / 114934 / 114934 | 146880 / 114934 / 73452 |

File PNG 的 DPR 2 角区与专业 CanvasKit 画布逐样本绝对差之和为 **0 / 3 / 0**，两个窗口都一样。两宽 DPR 2 的桌面 PNG 与 Native Skia 专业画布角区完全一致。DPR 1 的编辑/Play 摄像机可能落在半像素，保留原抗锯齿，不强制与文件原点逐样本相同。所有实测尺寸下，最外方角、圆弧保留点、描边带和灰色内孔四个探针一致。独立透明小稿的真 File PNG 在 1×/2× 的孔内 alpha = 0，同一环四边为 128，未叠画。[双端汇总](metrics.json) · [整组原始像素与可信输入](web/canvas.ndjson) · [同集成基线](baseline/canvas.ndjson) · [透明孔与排除项测试](../../../crates/op-render-export/tests/file_stroke_outputs.rs)

## 可编辑回执

- Web 走真实 Inspector 改三种 Join、取消选择、File → Export image、下载落盘。再验证 Undo 恰好一步恢复原像素，Bevel Save 得到 HTTP 200，经文件选择器重开，重新下载 PNG/SVG，确认内容、次页和原 Cap 保持。1298 × 1029、820 × 700 各跑 DPR 1/2。对相同单选导出的 PNG **和 SVG** 与基线逐字节比较。[宽 2× 基线 PNG](baseline/1298-2x-file-bevel.png) · [宽 2× R52 PNG](web/1298-2x-file-bevel.png) · [窄 1× 基线 PNG](baseline/820-1x-file-bevel.png) · [窄 1× R52 PNG](web/820-1x-file-bevel.png) · [真实向量 SVG](web/1298-2x-file-bevel.svg) · [重开后的可编辑稿](web/820-2x-reopened.op)
- Web 真键 `Ctrl+Enter` 进入 Play，点 Canvas 段后读屏幕像素，`Esc` 回原编辑器。Slides 版本只在独立副稿设置 scenario，真键 `1` 切到 100% 后取样。[宽 2× Play 基线](baseline/1298-2x-play-bevel.png) · [宽 2× Canvas Play](web/1298-2x-play-bevel.png) · [窄 1× Canvas Play](web/820-1x-play-bevel.png) · [Deck 原始回执](deck/canvas.ndjson)
- Native 真实 `WidgetHostNative` 与 Skia 离屏面在相同两宽和两 DPR 测 Inspector 输入、像素、一次 Undo、保存重开、实打 Play stage / Canvas 段和 Deck 控件。桌面文件测试走实际选定目标路径之后的 persistence writer/loader 和 PNG/SVG dispatcher，写出并读回 1×/2× PNG 及向量文件。不是物理 OS 实窗、系统文件选择框或读屏验收。[Skia 窄 2×](native/820-2x.json) · [Skia 宽 2× Deck](native/1298-2x-play-deck-bevel.png) · [桌面 2× PNG](native/file-bevel-2x.png) · [桌面向量](native/file-bevel.svg) · [桌面落盘稿](native/bevel.op)
- [R44 键路](regressions/r44.ndjson) · [R41 颜色/透明度](regressions/r41.ndjson) · [测试回执](test-results.txt)。不把用户原稿、账号、远端服务、其它画布几何、开放路径 Cap、设备 Play 或 MP4 算作本轮实测。

## 复跑

从仓根运行，需要匹配的 wasm-bindgen、已安装的 wasm32 目标、Node 22+ 和 Chrome。`BASE_PKG` 与 `BASE_DAEMON` 指向在独立 `7b5c04112` 工作树用相同命令构建的 bundle 与 daemon。脚本只编辑临时合成副本，不接触系统剪贴板。

```sh
out="$PWD/target/r52-evidence"
mkdir -p "$out/pkg"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

OPENPENCIL_REPLAY_DAEMON="$BASE_DAEMON" OPENPENCIL_R52_FILE=observe OPENPENCIL_R52_PLAY=canvas \
  node tools/replay-stroke-geometry-canvas.mjs "$out/baseline" "$BASE_PKG" verify
OPENPENCIL_R52_BASELINE="$out/baseline" OPENPENCIL_R52_FILE=verify OPENPENCIL_R52_PLAY=canvas \
  node tools/replay-stroke-geometry-canvas.mjs "$out/web" "$out/pkg" verify
OPENPENCIL_R52_BASELINE="$out/baseline" OPENPENCIL_R52_FILE=verify OPENPENCIL_R52_PLAY=deck \
  node tools/replay-stroke-geometry-canvas.mjs "$out/deck" "$out/pkg" verify
OPENPENCIL_R50_SKIA_DIR="$out/skia" cargo test --locked --offline -p op-host-native \
  --features gl-host,bundled-design-fonts --test stroke_geometry_canvas -- --nocapture
OPENPENCIL_R52_DESKTOP_DIR="$out/desktop" cargo test --locked --offline -p op-host-desktop \
  --bin openpencil-desktop desktop_file_page_keeps_join_pixels_vector_and_editable_source -- --nocapture
node tools/compare-stroke-file-outputs.mjs "$out/baseline" "$out/web" "$out/deck" \
  "$out/skia" "$out/desktop" > "$out/metrics.json"
cargo test --locked --offline -p op-render-export --test stroke_geometry_routes --test file_stroke_outputs
cargo test --locked --offline -p op-editor-ui --lib svg_export::
cargo test --locked --offline -p op-host-services --lib post_export_raster
cargo test --locked --offline -p op-host-desktop --test svg_leaf_isolation_receipt \
  --test svg_layer_blur_receipt --test svg_blur_shapes_receipt
node tools/replay-mixed-stroke.mjs "$out/r44" "$out/pkg" edges
node tools/replay-mixed-stroke.mjs "$out/r41" "$out/pkg" paint
```
