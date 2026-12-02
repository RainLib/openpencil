# R60 · Slides 边栏

以 `9e337f65a` 为前态，只重构编辑器 Slides 边栏。标题、分隔线、缩略图、编号、滚动区、固定底栏和 PDF 菜单共用 Rust 布局，绘制、鼠标命中和可访问控件使用相同的矩形和裁剪。缩略图沿用各端的真实场景并且不拉伸。选中用实底，键盘焦点是独立的可见描边。没有改画板内容、顶栏 Play、相机、时钟、PR 场景或 Jian。

## 同稿对照

同一组 A/C/B 矩形画板。A 为 630 × 420，C 为 500 × 260，B 为 260 × 300。先从匿名公开 [Pen 编辑器](https://app.pen.dev/) 打开新空白页，断网后通过鼠标和检查器逐一创建画板。OpenPencil 用 [R48 east 可编辑夹具](../r48-deck-fallback/east.op) 的独立临时副本。所有图为整张 DPR 2 PNG。定位读数用 CSS px，像素包络与 DOM 的小数边缘不必相同。

| 画面 | 1298 × 1029 | 820 × 900 |
|---|---|---|
| 新匿名 Pen | [宽](evidence/pen-wide.png) | [窄](evidence/pen-narrow.png) |
| 基线 CanvasKit | [宽](evidence/before-wide.png) | [窄](evidence/before-narrow.png) |
| R60 CanvasKit | [宽](evidence/canvaskit-wide.png) | [窄](evidence/canvaskit-narrow.png) |
| R60 Native Skia 宿主 | [宽](evidence/skia-wide.png) | [窄](evidence/skia-narrow.png) |

| 实测项 | Pen DOM | 基线 CanvasKit 像素 | R60 CanvasKit 像素 | R60 Native Skia 像素 |
|---|---:|---:|---:|---:|
| A 缩略图 | 227.55 × 152 | 168 × 112.5 | 228 × 152 | 228 × 152 |
| C 缩略图 | 291.47 × 152 | 216 × 112.5 | 292 × 152 | 291.5 × 152 |
| B 缩略图 | 131.81 × 152 | 97 × 112.5 | 131 × 152 | 130.5 × 152 |
| 首张图顶边 / 行节距 | 159 / 164 | 114 / 140.5 | 159 / 164 | 159 / 164 |

两种窗口下，参考栏宽均为 378。标题带 y95–143，图卡 x20、宽 354、高 160，行间隙 4，图圆角 8。不再用选中描边充当键盘焦点。色值和系统字形不声称相同。[测量 JSON](evidence/geometry.json) 保留 CSS 读数与像素包络。

宽/窄的 PDF 按钮分别在 y882 和 y753。宽版参考菜单约 (196,918,175.84,73)，窄版 y789。产品的常态菜单为同锚点的 176 × 73，放在边栏裁剪之外，覆盖下侧 Composer 并拦住菜单内的点击。空间不足时向上翻转。另在 640 × 720 CanvasKit 实测受限栏宽，检查了工具轨、Inspector、裁剪、Tab/Esc 和 Play。英文 Export PDF、尾端箭头和选区数量均完整显示。[小窗](evidence/canvaskit-compact-menu.png)

## 输入与范围

- **参考**。两宽分别从边缘 x384 往内、往外拖，光标和栏尺寸没有给出可达改宽证据，不能据此断言别的平台也无法拖改宽。正常图卡和编号拖动也未改变参考 A/C/B 顺序，Pen 重排手感未确认。复制自己的 A 到 11 张后实际 wheel 把两端 scroller 从 scrollTop 0 移到 620，卡宽由 354 变为 344，底栏固定。[宽参考输入轨迹](evidence/pen-wide-actions.json) · [窄参考输入轨迹](evidence/pen-narrow-actions.json)
- **产品**。CanvasKit 真点击 B。滚轮、拖动实际滚动条、滚轮经过固定底栏都保持相机和文档，滚动始终裁在标题与底栏之间。拖 A 到 C 后真实顺序为 C/A/B，节点内容和位置不变，一个 Cmd+Z 回到 A/C/B。Native 双宽过了 2× Skia 像素、鼠标拖排、唯一历史项和 Undo。保留 OpenPencil 原有可拖宽 gutter 及 compact touch 点按和一指滚动。普通触控尺寸的底栏与菜单目标至少 44 px。[Web 拖动](evidence/canvaskit-wide-drag.png) · [Skia 滚动](evidence/skia-narrow-scroll.png)
- **焦点**。实测参考 B → Present → Export PDF 可由 Tab 到达，菜单 Esc 回 Export PDF。产品保持这条路，当前可见画板是列表的一个 Tab 停点，画板名、实际文档选择与位置有独立语义。产品菜单用实际菜单项焦点，不宣称复刻 Pen 的焦点容器和动效。双端 Tab 和 Esc 未清除选中的 B。产品沿用点缩略图只取景的行为，与 Pen 点图卡会选中文档节点有区别。产品的选区 PDF 仍基于实际文档选择，回放先通过 Layers 选中 B。[Web 焦点](evidence/canvaskit-wide-focus.png) · [Skia 焦点](evidence/skia-wide-focus.png)
- **PDF 和 Present**。匿名 Pen 的两份离线稿都下载了全稿 3 页和 B 单页。CanvasKit 双宽的两个 HTTP 200 来自真实键盘全稿与鼠标选区 PDF，读回页数和 MediaBox 为 A/C/B 与仅 B。修复了 Web PDF 在抬手后排队但没有在该事件送出的缺口。Native 宿主验证两条真实文件意图及 B 范围，共用 Skia PDF writer 的 10 项测试通过，未打开 macOS 另存面板。两端真实 Present 均画出 B 的绿板。Esc 回原选择和视图。[宽 Web 回执](evidence/canvaskit-wide.json) · [窄 Web 回执](evidence/canvaskit-narrow.json) · [产品全稿](evidence/canvaskit-wide-all.pdf) · [产品选区](evidence/canvaskit-wide-selected.pdf)
- **旧稿和相机**。R54 原 `blank-split-certified` 双宽门禁仍命中 B，返回可见 C，zoom 为 73% / 40%，原有键盘移 B 与一步 Undo 都通过。Native 的 R54 三项断言通过。R15 原 Play 夹具和回放无修改。[原配对图](../r54-blank-return/evidence/pen-east-wide_split-return.png) · [R60 返回图](evidence/r54-wide-return.png) · [R54 R60 宽回执](evidence/r54-wide.json) · [R54 R60 窄回执](evidence/r54-narrow.json) · [R15 回执](evidence/r15-passed.json)

覆盖真实 CanvasKit 浏览器和 Skia 宿主，不外推到物理触屏、系统窗口、读屏、实机另存对话框或 Pen 系统端。长翻译仍可能省略，辅助名称保持完整。未声称整页一比一。

## 复跑

从仓库根运行。沿用本地 Cargo target 和一套字体/资源。合成稿只走临时 loopback，无需登录。

```bash
run="$(mktemp -d /tmp/op-r60.XXXXXX)"
CARGO_TARGET_DIR=target/r1-wasm cargo build --locked --offline --release \
  --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
wasm=target/r1-wasm/wasm32-unknown-unknown/release/op_host_web.wasm
mkdir -p "$run/stock/pkg"
wasm-bindgen --target web --out-dir "$run/stock/pkg" "$wasm"
bash tools/stage-web-assets.sh "$run/stock/pkg/assets"
cargo build --locked --offline -p op-host-web-server
node docs/testing/r60-slides-rail/replay.mjs "$run/stock/pkg" "$run/web-final"
node docs/testing/r60-slides-rail/replay.mjs "$run/stock/pkg" "$run/web-compact" compact
node docs/testing/r60-slides-rail/pen-reference.mjs "$run/pen-wide-final" wide
node docs/testing/r60-slides-rail/pen-reference.mjs "$run/pen-narrow-final" narrow
bash docs/testing/r60-slides-rail/stage.sh "$run/diagnostic" "$wasm" "$run/stock/pkg/assets"
node docs/testing/r60-slides-rail/compat.mjs "$run/diagnostic" "$run/compat-final"

cargo test --locked --offline -p op-editor-ui --lib slides_panel
OPENPENCIL_R60_NATIVE_OUT="$run/native" OPENPENCIL_R48_NATIVE_OUT="$run/native-return" \
  cargo test --locked --offline -p op-host-native --features gl-host \
  --test r60_slides_rail --test r48_deck_fallback -- --nocapture
cargo test --locked --offline -p op-host-native --features gl-host --lib slides
cargo test --locked --offline -p op-render-export --lib deck_pdf
cargo check --locked --offline -p op-host-desktop
```

重做精确基线时，把 `9e337f65a` 编译出的原始 CanvasKit bundle 传给同一 `replay.mjs`，输出到 `"$run/web-base"`，最后一个参数用 `before`。实际取证用同一基线 daemon 与资源跑前后 wasm。主回放的 bundle 不含诊断脚本，R54/R15 轨迹另用 `stage.sh` 加入既有观察器，不改可执行 wasm。运行 `node docs/testing/r60-slides-rail/compare.mjs "$run"` 可从原图与公开 DOM 数据复算表格。
