# R75 · 水平开 Path 的 Appearance

整合基线 `72f3efd74`。只给 R71 同一未变换、单选、单段水平开 Path 范围里的根级或固定 Frame 子节点换 Appearance。直接锁定图层、Line、矩形、混选和触屏 Inspector 都不迁入这一阶段。没有改渲染器、文件格式或协作能力。

## 匿名 Pen 的实际行为

`app.pen.dev` 在干净匿名 Chrome profile 打开空白稿后断网，只在自己画的根级和固定 Frame 子 Path 上测试。两宽 1298 × 1029、820 × 700 都是深色 DPR2，同一个 Path 切闭合和展开，不移动或变换节点。

- Appearance 在 Layout / Dimensions 后、Fill 前。四个选区 / 宽度组合的高度都是 76 pt。实际眼睛按钮和可编辑 Opacity 是该段的两个焦点，Shift+Tab 从 Opacity 到眼睛。右边圆角图标旁的 `0` 是禁用输入，`pointer-events: none`，不是可编辑数值。未见该段内的 Blend / Mask 入口。
- 键入 `43` 并提交真实改变画面，Undo 回 100。眼睛隐藏仍保留选区、同一个按钮能再次显示，也可 Undo。宽窗 Frame 内黑线在白底的实际 RGB 是 0 → 145 → 255，第二个白底探针保持 255。隐藏时 Pen 仍允许焦点进 Opacity。匿名右键及 Settings 子菜单没找到 Lock，故不宣称 Pen 已实测锁定后的 Inspector。[43% 原图](pen-opacity-43.png)
- 实滚 128 pt 时，宽窗闭合仅滚 48、展开仅滚 117，窄窗两种都滚足 128。旋转仍为 0°。Pen 磁盘重开不在本轮观测内。两个工具各自的合成文件笔画尺寸略有差别，下表比较控件与区段，不是整帧像素同一性。

| 证据 | 1298 × 1029 | 820 × 700 |
| --- | --- | --- |
| Pen 根级和框内 | [根级闭合](pen-wide-root-closed.png) / [框内展开](pen-wide-frame-expanded.png) | [根级闭合](pen-narrow-root-closed.png) / [框内展开](pen-narrow-frame-expanded.png) |
| CanvasKit 同稿 | [框内闭合](web-wide-closed.png) / [冷开双行备注与 43](web-wide-cold.png) | [框内闭合](web-narrow-closed.png) / [冷开双行备注与 43](web-narrow-cold.png) |
| Native Skia 同稿 | [框内闭合](skia-wide-closed.png) / [冷开](skia-wide-cold.png) | [框内闭合](skia-narrow-closed.png) / [冷开](skia-narrow-cold.png) |

## 实测的布局差

以下为固定 Frame 子 Path 未滚动的逻辑 y。括号里的两数分别对应 Context 闭合和展开。Pen 来自实际元素边界，产品用两个同稿 CanvasKit 构建的截图分隔线与语义控件边界交叉验证，R75 另有 Skia 宿主画面及同一帧的共享 Widget paint trace。y 按最近整数写，原始小数在记录里。

| Section 或实际触点 | Pen | OpenPencil R74 | OpenPencil R75 |
| --- | --- | --- | --- |
| Context 区段起点 | 124 | 118 | 118 |
| Alignment 区段起点 | 163 / 232 | 157 / 226 | 157 / 226 |
| Position 区段起点 | 239 / 308 | 233 / 302 | 233 / 302 |
| Layout（Pen）或 Dimensions 起点 | 345 / 414 | 343 / 412 | 343 / 412 |
| Appearance 或 Layer | 459–535 / 528–604 | 471–581 / 540–650 | 471–547 / 540–616 |
| Fill 起点 | 535 / 604 | 581 / 650 | 547 / 616 |
| Stroke 起点 | 574 / 643 | 617 / 686 | 583 / 652 |
| Opacity 顶边 | 496 / 565 | 495 / 564 | 508 / 577 |
| Weight / Width 顶边 | 657 / 726 | 695 / 764 | 661 / 730 |
| Cap 顶边 | 703 / 772 | 741 / 810 | 707 / 776 |

新 Appearance 本身的高度由标题、24 pt 操作行与实用边距组成，闭合是 76 pt。两个初始产品视口的 Opacity 与眼睛按钮分别在 508 / 577 和 479 / 548，均比 Pen 晚 12 pt。Width、Cap 的差从 **+38 缩到 +4 pt**，两种 Context 状态一致。Context 仍是 39 → 108，Alignment 按钮仍早 7 pt。上游 Position 仍缺参考的旋转和镜像入口，Dimensions 也没有迁成 Pen Layout。紧接 Stroke 的其他差异未改。R75 产品根级场景未取得 R56 专用 Cap 控件，不把框内 Width/Cap 的比较外推到根级。

## 已交付的动作和范围

- Opacity 沿用真实属性编辑、事务和 `opacity` 字段。按 Tab 只经过输入不会把早先缺省值或绑定的 `$r75-opaque` 写成常数。用眼睛走已有 `visible` 命令和撤销，隐藏的 Path 保留选区，可从同一按钮显示。OpenPencil 仍不允许编辑隐藏节点的 Opacity，这一点与实测 Pen 不同。没有用假圆角控件填这一列。
- 第二列是明写的 `Blend/Mask` 披露。展开复用两项原有选择器并增加一行 36 pt，能真实设置 Multiply 和 Alpha 再撤销。保留非默认已存配置，未手动关闭且新打开时会显示该行。这行和已有 Fill 变量入口是保留的产品差异，不冒称 Pen 同一控件分布。Motion、Interactions、Code、Alignment、Context 和 Stroke 的旧路由继续通过。[窄窗 Mask 菜单](web-mask-menu.png)
- 双端两宽实测根级、框内、闭合、展开及滚动。触点、Shift+Tab → 眼睛、Tab → Opacity → Blend/Mask、正常和隐藏画面、一次 Undo/Redo、保存与冷开均走真实宿主。黑线下方无选区装饰的像素探针，43% 时两套产品输出的红通道为 145、隐藏后 255，白底负控保持 255。Web 真 File Save 下载与新 profile File Open，Native 真 WidgetHost/AccessKit 与配置写出和新宿主重开。Native 未运行 macOS 前台窗口或 VoiceOver。
- 820 × 578 两种 Context 都实滚到 Width 后 Tab 到 Cap，Cap 仍在 y542–566。Line、矩形、锁定 Path、混选不出现新操作。Web 四种负控两宽共 8 张、Native 原有 Line 和矩形分状态 16 张均与原构建 PNG 逐字节相同。旧 `.op`、PNG 和 SVG 25 份逐字节相同，包含 R74 Context 和 R71 对齐两端旧稿。没有重跑或修改 MP4 或 Slides。[Web 短窗](web-short-tab.png) · [Skia 短窗](skia-short-tab.png)
- 287 项 Rust 测试通过（272 属性面板、12 真 Native 宿主、3 文件输出），24 次实际浏览器配置通过（含两个 CanvasKit 构建共 4 次结构前后复测及旧路径回归）。[实际保存的可编辑新稿](authored.op) · [量测和指纹](measurements.json)

## 复跑

使用 `target/r75-open-path-appearance-receipts` 存放完整原件。实测 Apple Silicon macOS 26.7.3、Chrome 158.0.8127.37，Native Skia raster 和浏览器 CanvasKit 均实际运行。基线浏览器包是 R74 `9c4f641b2`，与集成 `72f3efd74` 的 Git tree 相同。先按 [R74 构建步骤](../editor-open-path-context-r74/README.md) 准备本地 `pkg-after`、daemon 及既有 Web 资产。

```sh
out="$PWD/target/r75-open-path-appearance-receipts"
prior="$PWD/target/r74-open-path-context-receipts"
mkdir -p "$out/pkg"
OPENPENCIL_R75_REFERENCE=1 node tools/replay-stroke-geometry-pen.mjs "$out/pen-final"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
export OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server"
OPENPENCIL_R75_SKIA_DIR="$out/skia" OPENPENCIL_R74_SKIA_DIR="$out/skia-context" \
  OPENPENCIL_R71_SKIA_DIR="$out/skia-alignment" OPENPENCIL_R70_PANEL_DIR="$out/skia-upstream" \
  OPENPENCIL_R64_SKIA_DIR="$out/skia-cap" OPENPENCIL_R56_FILE_DIR="$out/native-files" \
  OPENPENCIL_R44_SKIA_DIR="$out/skia-r44" OPENPENCIL_R56_SKIA_DIR="$out/skia-r56" \
  cargo test --locked --offline -p op-host-native --features gl-host,bundled-design-fonts \
  --test open_cap_canvas --test mixed_typography_workspace -p op-render-export --test file_open_cap_outputs
cargo test --locked --offline -p op-editor-ui --lib property_panel
export CARGO_TARGET_DIR="$PWD/target/fx04-wasm"
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/op_host_web.wasm"
test -e "$out/pkg/assets" || ln -s "$prior/pkg-after/assets" "$out/pkg/assets"
export OPENPENCIL_R56_DPR=2
node tools/replay-open-cap-product.mjs "$out/web" "$out/pkg" appearance
OPENPENCIL_R75_AUTHORED_DIR="$out/web" \
  node tools/replay-open-cap-product.mjs "$out/web-cold" "$out/pkg" appearance-reopen
node tools/replay-open-cap-product.mjs "$out/web-layout-before" "$prior/pkg-after" appearance-layout
node tools/replay-open-cap-product.mjs "$out/web-layout-after" "$out/pkg" appearance-layout
```

旧产品回归按 R74 文档的 `context`、`context-reopen`、`alignment`、`alignment-reopen`、`inspector`、`inspector-reopen`、`upstream`、`edges` 同样运行，所用 bundle 改成上面的 `pkg`。计数不含失败的试跑。`pen-final` 有匿名 DOM 边界和可信键指针日志，`web-*`、`skia-*` 及 `native-files` 保存原始宿主画面和文件。
