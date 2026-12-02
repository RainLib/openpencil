# R67 · 单段开路径的 Stroke / Cap 独立行

基于 `923000545`。可绘制的单选 Line 或单段开 Path 现在在 Stroke 的 Width 下方显示 Cap，标题不再触发。保留 None、Round、Square 的真实端点、Default 空值、一次撤销和重做、保存冷重开，以及 R44 的矩形混选键路。Cap 用一个共享矩形供绘制、指针、AccessKit 和 Tab，下面的既有区域一起移动。没有改绘制资格、场景、渲染或导出逻辑。

## 量测与边界

用 R56 的两条合成直线，在全新匿名 Pen 草稿断网后编辑。两个窗口都量未滚动和确实滚动的同一节点，均为深色 2×。详见 [量测与对照](measurements.json)、[Pen 宽](pen-wide.png) 和 [Pen 窄已滚入](pen-narrow-scrolled.png)。

| 视口 | Pen Cap，CSS `x,y,w,h` | R67 CanvasKit / Skia Cap，逻辑 `x,y,w,h` |
| --- | --- | --- |
| 1298 × 1029 | `1169.5,703,78.5,24` | `1169.5,580,78.5,24` |
| 820 × 700 | `691.5,703,78.5,24`，初始在可视区外 | `691.5,580,78.5,24` |

- Pen 的 Stroke 标题框 y586，Weight y657，Join 和 Cap y703，Style y749，Effects 标题框 y800。Weight → Cap 和 Cap → Style 的顶边差都是 46 点。Cap 标签是高 12 点的行，距触发器顶边 16 点。实际宽窗滚动 32 点、窄窗滚动 240 点后，相对值不变。
- OpenPencil 的 Width 保持 y534、高 30 点，Pen 的 Weight 高 24 点而且与 Cap 同列。R64 Cap 在 y509，比 Width 高 25 点。R67 在 y580，比 Width 低 46 点。绝对纵向差从 194 减到 123 点，减少的 71 点来自补了独立行，其余正好是两端 Width 顶边差，包含此前面板密度和 Stroke 组内是否分开颜色与宽度。R64 与 R67 的 Stroke 标题实画墨迹均从 y517 开始，Weight 之前没有被移动。
- R67 只把 Cap 下方的内容推低 40 点。Effects 节锚从 y584 到 y624，实际 Web 首行墨迹从 y591 到 y631；Cap 底到 Effects 节锚 20 点。Pen Cap 底到 Effects 标题框是 73 点，中间有独立 Style。Position / Weight 双列、Join、Style/虚线以及 Pen 多选表现不在这次实现里，没有假控件或为它们预留空白高度。对齐的是 Cap 列及其相对行距，不是整个 Inspector 逐像素同版。
- 菜单仍是 126 × 92 点，每项 118 × 28 点。新的单选图标标出平头、圆头和方头及其端点，当前选项勾选与键盘高亮可同时区分。主题色、焦点环和内部裁切使用 OpenPencil 的既有规则。宽窗的选项左边会为菜单全部留在 rail 内向左裁让 1.5 点。没有修改 R44 的图标、排序或选项列表。

## 实测

- [Web 宽](web-wide.png)、[Web 窄菜单](web-narrow-menu.png)、[Skia 宽菜单](skia-wide-menu.png)、[Skia 短窗 Tab 焦点](skia-narrow-tab.png)。真实点击、Width → Tab Cap、Space、方向键、Esc、菜单中 Shift+Tab、减弱动效、即时绘制和无选区 / 曲线 / 多段 / 混选负控均回放。未指定 Cap 没有被自动规范成 None，Undo 恢复缺失键。
- 额外把窄窗降到 820 × 578，让 Cap 确实被裁掉。Web 和 Skia 由真实 Width Tab 后都移到 y542 并拿到焦点，滚回顶后也可用滚轮重新命中。两端滚轮分发步长本来不同，不能将一次滚轮手势等同于同一像素距离。Native 另在最大滚动位置实际点中下方 Effects 按钮。
- 在现有的真实 Chrome CanvasKit 和 Native Skia 宿主复测，包括新 Chrome profile、全新 Native 宿主重开、精确 Undo/Redo、与 R64 等同的两端点像素，以及两宽的 R44 矩形混选。原生 PNG/SVG 和浏览器真正下载的 .op / PNG / SVG 与 R64 回执对照。未操作 macOS 系统窗口、读屏、系统文件面板或剪贴板。没有改或重跑独立 MP4 门禁。

## 复跑

在仓库根目录。示例复用 R64 已构建的本地 Web daemon 和只读浏览器资源，Wasm 与 Native 宿主从本提交增量构建。

```sh
out="$PWD/target/r67-open-stroke-cap-row-receipts"
r64="$PWD/target/r64-open-cap-inspector-receipts"
mkdir -p "$out/pkg"
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
export OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server"
OPENPENCIL_R56_REFERENCE=1 OPENPENCIL_R64_REFERENCE=1 OPENPENCIL_R67_REFERENCE=1 \
  node tools/replay-stroke-geometry-pen.mjs "$out/pen-final"
cargo test --locked --offline -p op-editor-ui --lib property_panel
OPENPENCIL_R64_SKIA_DIR="$out/skia-final" OPENPENCIL_R56_SKIA_DIR="$out/skia-r56-final" \
  OPENPENCIL_R44_SKIA_DIR="$out/skia-r44-final" \
  cargo test --locked --offline -p op-host-native --features gl-host,bundled-design-fonts \
  --test open_cap_canvas --test mixed_typography_workspace
OPENPENCIL_R56_FILE_DIR="$out/native-files" \
  cargo test --locked --offline -p op-render-export --test file_open_cap_outputs
export CARGO_TARGET_DIR="$PWD/target/fx04-wasm"
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/op_host_web.wasm"
test -e "$out/pkg/assets" || ln -s "$r64/pkg/assets" "$out/pkg/assets"
OPENPENCIL_R56_DPR=2 node tools/replay-open-cap-product.mjs "$out/web-final" "$out/pkg" inspector
OPENPENCIL_R56_DPR=2 OPENPENCIL_R64_AUTHORED_DIR="$out/web-final" \
  node tools/replay-open-cap-product.mjs "$out/web-cold-final" "$out/pkg" inspector-reopen
node tools/replay-mixed-stroke.mjs "$out/web-r44-final" "$out/pkg" edges
```

278 项 Rust 测试通过，包括 268 项属性面板测试、7 项 Native 宿主测试及 3 项配置文件导出测试。6 个真实浏览器配置通过，含两宽编辑、全新 profile 重开和 R44 回归。17 组与 R64 比较的实际 .op / PNG / SVG 字节相同。完整日志、截图、下载和配置输出均留在 `target/r67-open-stroke-cap-row-receipts`。原 R64 [证据](../editor-open-cap-inspector-r64/README.md) 和合成夹具不变。
