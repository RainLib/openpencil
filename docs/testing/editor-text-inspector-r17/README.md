# R17 · 文字与混合选区检查器

集成基线 `d89cae81a`。本次覆盖 I01 的文字单选、文字＋矩形混选，及 ED-01 的真实编辑、恢复与持久化。S03 只复验 R12 已存在的三项连续选择。没有改 Layers 选区模型、Rectangle/Frame 的专属布局、Zoom、文件、渲染器、Play 或导出。

## 同尺寸对照

Chrome 独立匿名空稿，1298 × 1029 CSS px、DPR 2、深色。Pen 从公开编辑器进入，确认 Layers 为空、切离线后才在新稿里用 UI 画 Frame、Rectangle 和文字 `Studio notes`。未接触已有稿、账号和内部实现。产品侧是本机 loopback daemon、真实 CanvasKit，加上同一份 [可编辑 .op](../fixtures/editor-text-inspector.op) 的临时副本。它额外有一个未被修改的兄弟层和一个独立的第二页。

| 状态 | 匿名 Pen | OpenPencil 基线 | OpenPencil R17 |
| --- | --- | --- | --- |
| 1298 文字 | [文字](pen/pen-text.png) | [文字](before/1298-text.png) | [文字](canvas/1298-text.png)、[Tab 到行高](canvas/1298-typography-tab.png) |
| 1298 混选 | [混选](pen/pen-mixed.png)、[滚动](pen/pen-mixed-scrolled.png) | [混选](before/1298-mixed.png) | [混选](canvas/1298-mixed.png)、[批改 X 后](canvas/1298-mixed-x-committed.png)、[三项选区](canvas/1298-range.png) |
| 收起再开 | [收起](pen/pen-text-collapsed.png)、[重开](pen/pen-text-reopened.png) | [收起](before/1298-closed.png) | [收起](canvas/1298-closed.png)、[重开文件并重选](canvas/1298-reopened.png) |
| 820 × 700 深色、DPR 2 | 本轮未采 | [文字](before/820-text.png)、[混选](before/820-mixed.png) | [混选](canvas/820-mixed.png)、[检查器滚动后](canvas/820-text-before-input.png)、[Tab](canvas/820-typography-tab.png)、[仓内副本重开](canvas/820-reopened.png) |

[Pen 原始 DOM 与可信输入](pen/pen-inspector.ndjson) 按状态保留，不带账号或文档 URL。以下 Pen 量测是一次匿名样本的事实，不外推到未观察的控件或时间线。

- **文字**。Pen 的侧栏为 `(1069,52,221,969)`，收起时 `(1069,52,221,40)`，展开内容高 1084。顺序为 Context、Alignment、Position、Layout/Dimensions/Resizing、Appearance、Fill、Typography、Effects、Code、Export。X/Y 分栏，W/H 在 Auto 状态禁用。实测 `Regular` 右侧 `16` 输入框是 `(1183.5,724,92.5,24)`，无可读的输入名。Tab 到显示 `Auto` 的行高 `(1085,770,92.5,24)`，Enter 后及再 Esc 未留下活动输入。没有据此推写 Pen 字体变体、控件协议或动效时长。
- **混选**。Pen 标题 `2 selected`，X/Y 显示 `Mixed`，X 在 `(1085,205,92.5,24)` 可输入，两层的共同 Rotation 是 `0°`，W/H 为 `Mixed` 且禁用。将 X 写 `111` 后分别选回文字和矩形，两者的 X 均为 `111`。样本两层 Opacity 都是 `100`，Fill 有 `Mixed fills`。框内滚了 75 CSS px（内容 1044，视口 969）。Typography、Stroke 等更多控件确实可见，但没有把它们的可写或批改语义当作已证实。
- **R17**。共享检查器保留紧凑分栏、组序、固定标题、真实文本增长、字体和字重选择、填充、效果与既有代码/导出入口。未在文字装入 Pen 的 Create Component 或 flex 按钮，后续文字组约提前 31–32 CSS px，已有样稿行高仍显示百分比而非 `Auto`。混选只开放具备真实语义的共同属性。只有同一绝对坐标空间的选区可批改 X/Y，旋转与不透明度也使用实际共同值。非统一坐标、锁定层或表达式绑定不做不安全的部分写入。Layout 在共同位置保持尺寸只读，说明“Dimensions follow each layer”，不放占位的类型专属按钮。混选省去了 Pen 的类型专属段，故同尺寸混选仍是 **221 × 624**，不是 Pen 的 221 × 969。两端还有不同的字形、代码区构成、选框描边及工作区取景。没有宣称像素同版。

## 实际产品回执

[基线浏览器](before/receipts.ndjson) 的混选位置来自选区锚点、宽高来自包围盒，点位置没有输入焦点。[R17 浏览器回放](canvas/receipts.ndjson) 在两个窗宽都验证了以下实际状态。

- 点击 Layers 中的文字、Shift+矩形，检查器为两项。把 X `68 / 287` 批改为 `111 / 111`，在不同初值 `100 / 65` 的 Opacity 上把两项写成 `72 / 72`。原值分别用一次 Undo 恢复。命令面板中之后的 Undo 是禁用的。第三层 `studio-third` 和第二页不变，锁定、跨父级坐标、不变、无效输入与聚焦不量化原小数另有 Rust 反例。
- 从文字行到第三行 Shift 选范围，实际选区 `studio-text / studio-rect / studio-third`。两种窗宽同时核对文件态选区、可访问图层树选中、Inspector `3 items`，以及实绘三个节点顶边各 `8/8` 个蓝色采样位置。没有改 R12 的 Canvas 选区或图层重排。
- 字号 `16 → 24`，Tab 提交且移动到 Line Height，IME 代理随共享字段矩形移动而不是留在源框。浏览器的实际锚点分别为宽窗 `(1109,763)`、窄窗 `(631,683)`。输入待定的 `180` 后 Esc，撤销草稿并退出输入，行高仍是 `1.2`。一次 Undo 把字号恢复 `16`，随后用 Enter 提交 `24`。820 窄窗的轮事件使属性行上移 80 CSS px，但拟合稿边界不变。侧栏折叠与重开后保留 Text，Zoom 控件两宽各横移 229 px 并复位。窄窗画布实际编辑用已有 Zoom to Selection，不用改 DOM 来移动稿件。
- 双击绘制出来的文字并进入实际浏览器输入。Chromium 机械合成 `中文`，组合期间文档还为 `Studio notes`，结束写入 `Studio 中文`。Undo 还原内容同时保留字号 `24`。再次编辑后通过真实 File → Save 得到 HTTP 200 和保存文件。File → Open file 通过实际文件选择器重新载入副本，历史为空，然后重选文字。从这个已脱离 daemon 的打开件再 Save 下载，读回两页并逐项核对与第一次保存一致。未改其它层或页。
- [Native Skia 回执](skia/receipts.ndjson) 使用同一 fixture、真实 Skia raster 和 WidgetHostNative 的 paint、pointer、key、wheel、AccessKit。两宽都核对混选批改、`0→1→0` 历史、三项、Inspector 和 Zoom/相机、字号与行高焦点位置。见 [宽窗](skia/1298-typography-tab.png)、[窄窗](skia/820-typography-tab.png)。这是宿主模拟，不是 winit 窗口、物理 CJK 输入法、账户协作或读屏实测。没有测试 Pen 820 宽、实体 IME 候选窗、Pen OS 窗口或不同账号。

## 复跑

以下从本工作树根目录执行。需要 Rust wasm32 目标、匹配 `Cargo.lock` 的 `wasm-bindgen`、Node（WebSocket/fetch）及 Chrome。`OPENPENCIL_CHROME_BIN` 可选择其它本机 Chromium 的路径。脚本只启动一次性 profile、临时工作稿和回环 daemon，不登录，不调用提供商。

```sh
out="$PWD/target/r17-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"
node tools/replay-text-inspector.mjs "$out/canvas" "$out/pkg"
node tools/replay-text-inspector-pen.mjs "$out/pen"
OPENPENCIL_R17_SKIA_DIR="$out/skia" cargo test --locked -p op-host-native \
  --features gl-host --test text_inspector_workspace --test editor_layer_tree -- --nocapture
python3 scripts/r5-inspector/replay.py --daemon target/debug/op-host-web-server \
  --bundle "$out/pkg" --out "$out/r5-r7"
cargo test --locked -p op-editor-core -p op-editor-ui --lib
cargo test --locked -p op-host-web --features canvaskit
```

有 `d89cae81a` 的 CanvasKit bundle 时，`node tools/replay-text-inspector.mjs "$out/before" BASELINE_BUNDLE observe` 重现两宽前测，使用同一个副本起点。Pen 脚本只重放已经量过的匿名窗口，若匿名页面改版或无法建立空稿，不能把产品证据当 Pen 替代品。

[独立分支的测试摘要](test-results.txt) 保留最初的 Zoom 断言失败和基线复现。它原本期待打开后按一次 ↓ 即选中 50%，R10 的首项已经是「放大」。合流用实际方向键选中可访问的 50%，Enter 前相机不变，Enter 后仍断言精确 0.5。未改产品菜单或过滤测试。浏览器复跑现在也保留实际保存和重开后的 `.op`，命名为 `1298-saved.op`、`1298-reopened.op` 以及对应的 820 窗宽文件。 [原始断言输出](native-zoom-baseline.txt)
