# R50 · 让已保存的 Join 画进专业画布

ED-01，从 `b2f598781`（R44）起。**显式设为 Center 的直角矩形描边，现在会按 Miter、Round 或 Bevel 改变真实画布像素。** R44 Inspector 写入的原字段、一次 Undo 和保存重开不变。开放路径三种 Cap 的 Pen 差异已实测，OpenPencil 本轮只保留其落盘，未改路径渲染。

## 匿名 Pen 实测

独立 Chrome guest 空稿，断网后通过 Layers、绘图和 Inspector 正常交互创建。矩形和两点开放路径均是同一白色 Frame 的二级子层。1298 × 1029 CSS px、DPR 2、深色，黑色实描边、Weight 24、旋转 0°、Zoom 100%。拍摄时取消选择，避免把选框和锚点当成描边。参考程序只读可见控件和屏幕，不读取内部文档或账号。

- Center 矩形左上外角的有效覆盖，Miter 占最外方角，Round 省去最外方角而保留圆弧内点，Bevel 再削去这个内点。将位置切换到 Inside 后，本样稿内角 16 × 16 CSS px 的取样区在三种 Join 下完全相同，不能从 Center 推断 Inside 的通用算法。[Miter](pen/join-miter.png) · [Round](pen/join-round.png) · [Bevel](pen/join-bevel.png) · [Inside Miter](pen/inside-miter.png) · [Inside Bevel](pen/inside-bevel.png)
- 同一画板内的水平开放路径，两端分别以原始端点为界取样。None 在端点外没有黑像素，Round 和 Square 的外延均为 12 CSS px。距端点横向 10 px、纵向 10 px 的点只在 Square 内。撤销 Square 后，两端每个取样像素都恢复到 Round。[None](pen/cap-none.png) · [Round](pen/cap-round.png) · [Square](pen/cap-square.png) · [撤销](pen/cap-undo.png)
- [Pen 原始回执](pen/pen.ndjson) 包含实际控件、层级、可信输入、取样位置、灰度矩阵和边界。覆盖用白底上黑色描边的 `255 − red` 表示。Inside 另用原矩形的灰色填充 `#CCC` 作背景基准。这是合成后的有效覆盖，不是截图 PNG 的 alpha 通道。

## OpenPencil 共享方案与验收

`PenStroke` 原本保留 `join/cap`，但 `stroke_to_payload` 与 Jian `SceneStroke` 只传递颜色、宽度、分边和位置。R50 在 OpenPencil 自有的 `SceneBuildCache` 上伴随专业活跃页缓存显式 Join 的轮廓，由共享矩形 painter 使用已有的抗锯齿 even-odd path fill。轮廓为文档单位，画布按当前变换投影，单次绘制外轮廓与内孔避免叠涂。WASM/Skia 走相同形状语义，不改 Jian、后端默认 stroke 或导出门禁。

仅适用标明 Center、实色、无 dash、正数统一宽度小于两边、无圆角/子层/遮罩/效果的普通矩形。宽度 0、未写 Join、Inside/Outside、分边及其他不满足条件的形状仍走旧画法。闭合矩形没有开放端，本轮不为 Cap 增加虚假效果。

同为 1298 × 1029、DPR 2、100% 的黑色外角覆盖总和。数值为每个物理像素 0–255 的覆盖相加，不作像素级 1:1 主张。Pen 的 Miter 扫描上缘在 y=280.5，产品是在自己合成画板的原点取样。

| 实测路径 | Miter | Round | Bevel |
| --- | ---: | ---: | ---: |
| 匿名 Pen | 140760 | 108560 | 67436 |
| R44 基线 CanvasKit，编辑已写值 | 114934 | 114934 | 114934 |
| R50 CanvasKit | 146880 | 114934 | 73452 |
| R50 Native Skia | 146880 | 114937 | 73452 |

- CanvasKit、Native Skia 均经 1298 × 1029 和 820 × 700、DPR 1 和 2 四种组合，真实选择 Text + Rectangle、点 Join、一次撤销、另选 Bevel 后保存重开。撤销像素与 Miter 相同，重开与 Bevel 相同。宽窗另通过真实 Zoom 200% 菜单验证 Bevel 保持角部特征。
- [精确基线原始回执](baseline/canvas.ndjson) · [CanvasKit 原始回执](canvas/canvas.ndjson) · [宽 2× Bevel](canvas/1298-2x-bevel.png) · [窄 1× Round](canvas/820-1x-round.png) · [宽 2×、Zoom 200%](canvas/1298-2x-zoom-200.png)。四组未显式填写 Join 的对照角区与 R44 基线逐像素一致。
- [Native Skia 宽 2×](skia/1298-2x-bevel.png) · [Native Skia 窄 1×](skia/820-1x-round.png) · [Native 窄 2×回执](skia/820-2x.json) · [Native 宽 2×回执](skia/1298-2x.json)。这是来自产品宿主的离屏 Skia，不是 OS 实窗显示或读屏验证。
- [CanvasKit 宽窗落盘](canvas/1298-2x-saved.op) · [CanvasKit 窄窗重开后保存](canvas/820-2x-reopened.op) · [Native 窄窗落盘](skia/820-2x-saved.op)。Web 用实际 HTTP 200 Save、文件选择器、再 Save 下载。Native 用实际宿主菜单意图、writer、临时落盘和宿主 Open 替换。整份文档比较保留未编辑节点、多页、原 Cap、Stroke 颜色和宽度。

## 其它路线的边界

| 路线 | 数据和绘制 | R50 变化与实测 |
| --- | --- | --- |
| 专业编辑画布 | `op-pen-loader::SceneBuildCache` 把派生轮廓与活跃页配对，`CanvasViewport` 将其交给共享 `paint_contents`。Native 的正常画面和 pan-cache 路径接同一缓存 | 支持上文的显式 Center Join。没有扩全局 stroke |
| Play | `op-preview-core::session` 用 `pen_document_to_layout_scene_for_preview_with_measure` 建场景，经 `session_paint`／`paint_framed` 绘制。不接专业画布的辅助轮廓 | 测试确认三组 Join/Cap 的 Play 场景相同，不声称实际播放窗口样式变化 |
| File PNG | Web File raster 走本地 `/api/export/raster`，Native 和 daemon 的页面导出驱动 `op-render-export::scene_painter` 的公共 painter 入口，不传专业轮廓 | 实际页面 PNG 生产器在三组 Join/Cap 下生成字节相同的 PNG |
| File SVG | `editor_state_to_active_page_export_layout_scene` 给 `serialize_file_svg`，由向量写出路径单独处理 Stroke | 实际 File SVG serializer 输出相同。不是新轮廓的 SVG 导出验收 |

没有接真实 OS 输入，也没有说 Play、File PNG/SVG、路径 Cap、效果或其他 Stroke 位置已同版。MP4 和现有 Jian gitlink 不变。

## 复跑

从仓根执行。需要 Chrome、Node 22+、rust wasm32 目标和匹配的 wasm-bindgen。把 R44 `b2f598781` 的独立 bundle 路径设为 `BASE_PKG`。各脚本新建独立草稿或本地副本。

```sh
out="$PWD/target/r50-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

node tools/replay-stroke-geometry-pen.mjs "$out/pen"
node tools/replay-stroke-geometry-canvas.mjs "$out/baseline" "$BASE_PKG" observe
OPENPENCIL_R50_BASELINE_RECEIPT="$out/baseline/canvas.ndjson" \
  node tools/replay-stroke-geometry-canvas.mjs "$out/canvas" "$out/pkg" verify
OPENPENCIL_R50_SKIA_DIR="$out/skia" cargo test --locked -p op-host-native \
  --features gl-host,bundled-design-fonts --test stroke_geometry_canvas -- --nocapture
cargo test --locked -p op-pen-loader canvas_stroke_geometry --lib
cargo test --locked -p op-render-export --test stroke_geometry_routes

node tools/replay-mixed-stroke.mjs "$out/r44" "$out/pkg" edges
node tools/replay-mixed-stroke.mjs "$out/r41" "$out/pkg" paint
node tools/replay-mixed-stroke.mjs "$out/r38" "$out/pkg" verify
node tools/replay-mixed-inspector.mjs "$out/r34" "$out/pkg" verify
OPENPENCIL_R29_NAMED_INTER=1 OPENPENCIL_R29_NARROW=1 OPENPENCIL_R29_BATCH=r25-boundary \
  OPENPENCIL_R29_VERIFY=1 node tools/replay-auto-leading-product.mjs "$out/r29" "$out/pkg"
cargo test --locked -p op-host-native --features gl-host,bundled-design-fonts \
  --test mixed_typography_workspace
```

[构建、测试与回归记录](test-results.txt) · [R44 回执](regressions/r44.ndjson) · [R41 回执](regressions/r41.ndjson) · [File PNG/SVG 测试](regressions/export.txt)
