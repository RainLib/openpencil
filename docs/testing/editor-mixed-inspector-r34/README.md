# R34 · 混选 Inspector 的文字子集

以 `2b3c6fc93` 为基线，覆盖 UX-01 / ED-01 的混选属性与 I01 检查器锚点切片。**混选文字和矩形时，字号与行高只写入选中的文字层。** 矩形、未选图层、第二页和整个选区都不受影响。两个真实字段复用原有 Rust 属性输入、历史与文本尺寸规则。没有改渲染器、Layers、放映或导出。

## 同宽实测

独立匿名 Pen 空稿，先确认 Layers 为空，再离线用普通鼠标和键盘画 Frame、Rectangle，写入 `Studio notes`。两组均为深色、DPR 2。窄稿先按同样方式创建，再将 viewport 改为 820×700 后操作。OpenPencil 使用同构的[可编辑 .op 副本](../fixtures/editor-mixed-inspector.op)，并保留 R17 用于检查混值的矩形透明度 .65，所以两端共同透明度读数不相同。

| CSS 视口 | 匿名 Pen | OpenPencil 基线 | OpenPencil R34 |
| --- | --- | --- | --- |
| 1298×1029 | [221×969](pen/1298-mixed-top.png) | [221×624](before/canvas/1298-mixed-top.png) | [221×815](after/canvas/1298-mixed-top.png) |
| 820×700 | [221×640](pen/820-mixed-top.png) | [221×624](before/canvas/820-mixed-top.png) | [221×640](after/canvas/820-mixed-top.png) |
| 1298×1029 · 字号 Tab 到行高 | [Pen](pen/1298-mixed-font-tab.png) | 不适用 | [CanvasKit](after/canvas/1298-mixed-font-tab.png) · [Skia](after/skia/1298-mixed-font-tab.png) |
| 820×700 · 字号 Tab 到行高 | [Pen](pen/820-mixed-font-tab.png) | 不适用 | [CanvasKit](after/canvas/820-mixed-font-tab.png) · [Skia](after/skia/820-mixed-font-tab.png) |
| 双宽 · 滚动 | [宽](pen/1298-mixed-scroll.png) · [窄](pen/820-mixed-scroll.png) | 无溢出 | [宽](after/canvas/1298-mixed-scroll.png) · [窄](after/canvas/820-mixed-scroll.png) |

- 无描边的两层选区在 Pen 依次显示 Alignment、Position、Layout、Appearance、Fill、Stroke、Typography、Effects、Code、Export。面板左上角为 (1069,52) 或 (591,52)，可滚内容 1044 px。宽、窄最大滚动量分别为 75、404 px。整个 Inspector 关到 40 px 高，开回原选区。单击 Typography 或 Stroke 标题没有折叠。W/H 显示 Mixed 且禁用，字号与行高是可编辑输入。[宽窗原始记录](pen/1298-pen.ndjson) · [窄窗原始记录](pen/820-pen.ndjson)
- 两窗中，混选字号从 16 改成 24 后 Tab 进入行高 Auto，键入未提交的 150% 再 Esc，焦点离开输入，行高仍为 Auto，两个图层继续选中。随后实际 Enter 提交行高 150%，重选单个文字可读到 150%。前后逐一检查单选矩形的可见字段不变。一次撤销回到 Auto 且保留字号 24，下一次撤销才恢复字号 16。另在宽窗同父选中两个文字加矩形，字号 16/20 和 Auto/125% 均显示 Mixed。提交字号 22 后分别单选读到两个 22，一次撤销还原 16/20。[两项混值](pen/1298-three-mixed-font-values.png) · [实际批改](pen/1298-three-font-enter.png)
- Pen 的 Stroke 在无描边时仅有分组及加号。先对单个矩形加真实描边再混选，两窗均显示颜色 `000000`、不透明度 100%、宽 1 的可编辑属性。可滚内容从 1044 增为 1219 px，Typography 标题未滚动时从 y629 移至 y804。没有在混选里提交描边编辑，因此不知道 Pen 的批改目标，不能由截图推断。[宽](pen/1298-mixed-with-rectangle-stroke.png) · [窄](pen/820-mixed-with-rectangle-stroke.png)
- R34 保持面板宽度、右锚和早期分组位置。无描边时，未滚动的两个输入框顶边与 Pen 实测的 y684 / y730 一致，宽均 92.5 px。窄窗的面板可滚 175 px，Tab 会自动露出目标行。两端已实现的字号与行高命中及焦点有效。CanvasKit 的窄窗滚动改变属性区域像素，不改变画布采样，关闭时 Zoom 沿原路径右移 229 px。Pen 内容整体随滚动，产品保留原有固定标题。[CanvasKit 轨迹](after/canvas/receipts.ndjson) · [Skia 轨迹](after/skia/receipts.ndjson)

## 状态验收

- CanvasKit 两窗都用真实鼠标、Shift 范围、可信输入、Tab、Enter、Esc 和 Undo。原始节点 `studio-text` 的 Auto 宽高、`studio-review` 的固定 W=92 继续使用 R21 规则。三项范围的每一项在实际画布都测到 8/8 蓝色选框采样点，选区与 Layers 和 Inspector 一致。两个选中文字字号 `16/20 → 22/22 → 16/20`，一次 Undo 还原且历史没有第二步。混选行高未输入直接 Enter 不清除原有比例。单测覆盖显式 px 行高按各文字字号分别换算，未改动显式比例或 Auto 的底层定义。
- 真实 File > Save 返回 200 并落盘，之后经真实文件选择器重开，无旧选区及历史。再次选择三个兄弟节点，两个文字保持 22 / 150%，矩形身份及顺序不变，另存下载与原文件页数据相同。[宽窗保存](after/canvas/1298-saved.op) · [宽窗重开](after/canvas/1298-reopened.op) · [窄窗保存](after/canvas/820-saved.op) · [窄窗重开](after/canvas/820-reopened.op)
- Native 使用真实 Skia raster、WidgetHostNative paint、命中、Tab/Esc/Enter、实际选区状态和历史深度。文件回放用实际菜单意图、临时文件路径、共享格式和真正的宿主文档替换，无 OS 文件选择器。两种宽度均验证 `[0,1,0]` 的单项编辑撤销及两项独立历史。[宽窗重开](after/skia/1298-reopened.png) · [窄窗重开](after/skia/820-reopened.png)
- 既有 R17 公共 X / 透明度和 R12 范围在两窗复跑通过。由于 Opacity 后新增真实 Tab 站点，旧 R17 脚本仍从该站点 Undo，再 Esc 离开输入后调用 R7 查询历史。基线写入共同 X 后与候选写入字号后，daemon 的独立 selection 缓存都读为空，浏览器 Layers 与 Inspector 始终保留选区。回执分别记录 daemon 值和浏览器选区，R34 不改同步路径。[基线轨迹](before/canvas/receipts.ndjson) · [测试回执](test-results.txt)

## 留下的差异

只扩展既有 Text＋Rectangle 混选识别，不扩到 Frame、实例或其他混选组合。产品 Stroke 是实值摘要，不开放批量描边。字体族、字重和字距是文本摘要，无假下拉，未对齐字体变体、字距和对齐的批改。仍保留 R17 的共同 Layout、顶部工具和原有 Code 入口，没有为了补到 969 px 加占位按钮，不能宣称像素同版。匿名参考不推断字体二进制、登录态或未走的账户路径。Skia 是原生共享宿主实测，不是 OS 实窗，未验物理 IME 候选或读屏。

## 复跑

从仓根运行。需要 Node 22+、Chrome、wasm32 目标和 Cargo.lock 对应的 wasm-bindgen。使用一次性的 Chrome profile 和本地 daemon，不碰现有 Pen 稿。把以同样命令从 `2b3c6fc93` 已构建的 bundle 路径传给 `observe` 可复跑精确基线。

```sh
out="$PWD/target/r34-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

node tools/replay-mixed-inspector-pen.mjs "$out/pen"
node tools/replay-mixed-inspector.mjs "$out/canvas" "$out/pkg" verify
node tools/replay-mixed-inspector.mjs "$out/before" "$BASE_PKG" observe
OPENPENCIL_R34_SKIA_DIR="$out/skia" cargo test --locked -p op-host-native \
  --features gl-host,bundled-design-fonts --test mixed_typography_workspace -- --nocapture
node tools/replay-text-inspector.mjs "$out/r17" "$out/pkg" verify
node tools/replay-text-sizing.mjs "$out/r21" "$out/pkg" verify
node tools/replay-text-metrics.mjs "$out/r25" "$out/pkg" verify
OPENPENCIL_R29_NAMED_INTER=1 OPENPENCIL_R29_NARROW=1 OPENPENCIL_R29_BATCH=r25-boundary \
  OPENPENCIL_R29_VERIFY=1 node tools/replay-auto-leading-product.mjs "$out/r29" "$out/pkg"
```
