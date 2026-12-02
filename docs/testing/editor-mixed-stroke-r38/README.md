# R38 · 混选描边宽度

基线为 `7df3e33b7`。本轮只改 Rust 共享 Inspector。**混选描边宽度只改选区中已经带描边的矩形。** 有样式的两个矩形可以一次更新，选中的文字、无描边矩形和未选的有描边矩形都不变。宽度 0 保留原样式，不借用单选路径的移除行为。每次编辑只有一个历史步骤。

## 匿名 Pen 实测

每个宽度使用独立匿名 Chrome profile，经公开首页创建空稿。确认 Layers 为空，然后在离线状态下经正常鼠标、键盘画与 R34 同构的 Frame、文字和矩形。窄窗在创建完样稿后改为 820×700，随后从头操作。没有打开原稿、帐号、设置页或云端保存。产品使用保留 R34 文字、画板、部分矩形与透明度的[可编辑派生副本](../fixtures/editor-mixed-stroke.op)。不把字体显示或画布取景等同于视觉同版。

| 状态 | Pen 1298×1029 | OpenPencil 1298×1029 | Pen 820×700 | OpenPencil 820×700 |
| --- | --- | --- | --- | --- |
| 无描边，Stroke 在 Typography 前 | [参考](pen/1298-no-stroke.png) | [产品](after/canvas/1298-no-stroke.png) | [参考](pen/820-no-stroke.png) | [产品](after/canvas/820-no-stroke.png) |
| 一项带描边，输入出现 | [参考](pen/1298-one-stroked-top.png) | [基线](before/canvas/1298-one-stroked-top.png) → [产品](after/canvas/1298-one-stroked-top.png) | [参考](pen/820-one-stroked-top.png) | [基线](before/canvas/820-one-stroked-top.png) → [产品](after/canvas/820-one-stroked-top.png) |
| 一项带描边，实际滚动 | [参考](pen/1298-one-stroked-scroll.png) | [产品](after/canvas/1298-one-stroked-scroll.png) | [参考](pen/820-one-stroked-scroll.png) | [产品](after/canvas/820-one-stroked-scroll.png) |
| 两项带描边，混值 1 / 3 | [参考](pen/1298-two-stroked-top.png) | [产品](after/canvas/1298-two-stroked-top.png) | [参考](pen/820-two-stroked-top.png) | [产品](after/canvas/820-two-stroked-top.png) |
| 两项带描边，另选无描边矩形，提交 8 | [参考](pen/1298-partial-width-enter.png) | [产品](after/canvas/1298-partial-width-enter.png) | [参考](pen/820-partial-width-enter.png) | [产品](after/canvas/820-partial-width-enter.png) |

- 两个 DPR 2 深色视口都实测宽度写入、单独重选各节点、撤销。文字＋Outline A 时只有 A 从 1 到 6。与 Outline B 一起选中时宽度先读 Mixed，Enter 后分别读到 7 / 7。再把 Plain 加进范围后宽度仍可编辑，变成 8 / 8，Plain 不产生描边。文字没有 Stroke。选区外有实际宽度 4 的 Untouched 不变。每次撤销复原各自宽度或还原原先没有描边的状态。最后输入 0 后个别重选仍有黑色描边样式和宽度 0。[宽窗原始回执](pen/1298-pen.ndjson) · [窄窗原始回执](pen/820-pen.ndjson)
- Pen 无描边仅有标题和加号。真实点击加号，A 有宽度 1，文字、其他矩形没有，一次 Undo 移除。已有描边时，一项或两项带描边都是颜色／透明度、Position／Weight、Join／Cap、Style 的组序。部分矩形未描边时没有颜色输入，仍有 Width。Pen 的 Esc 取消宽度 9 的草稿并保留选区，Enter 提交后离开输入，Tab 提交后去 Join 的真实 combobox。宽、窄窗均在 Layers 行、右键菜单和 Settings 子菜单寻找锁定入口，未找到可执行的 Lock，所以 Pen 的锁定行为仍未知。
- 未滚动时 Pen 的 Stroke 标题保持 y590，Typography 由无描边的 y629 移到完整的 y804 或部分样式的 y796。宽度框为 `(1169.5,661,78.5,24)` 或 `(691.5,661,78.5,24)`，部分样式时向上 8 px。产品的真实命中与画面使用同一尺寸和顺序。全样式的 Stroke 比无描边增加 175 px，部分样式增加 167 px，来自真实状态摘要和宽度行。Pen 全样式内容长 1219 px。实滚宽窗 250 px、窄窗 540 px（尚可至 579）。产品同态内容长 990 px，宿主实滚到底 21 / 350 px。两端可见面板同为 221×969 / 221×640，剩余内容并未对齐。产品窄窗 Tab 自动露出字段，滚动不移动画布。

## 产品回执和边界

- 相对基线只读摘要，新增真实宽度字段。颜色、透明度、位置、连接、端点、实线／虚线是已有描边的真实只读摘要。没有加描边、颜色编辑、去除按钮或菜单假停靠点。产品 Tab 提交宽度后转现有真实字号，再转行高。Esc 与 Enter 的取消／提交流程和选区保留已测。多边宽度或任一目标被锁时，宽度不可点、不可批改，不会只写入剩下的目标。支持范围仍是 R34 的 Text＋Rectangle 混选。没有从公开观察推断复杂描边、多 paint、其他形状、账号态或协作权限。
- 正常 CanvasKit 在两宽做实际范围选择、输入、保存与文件选择器重开。保存接口返回 200，重开后没有旧历史。实际下载的页内容和保存值一致。A / B 为 8 / 8，Plain 无描边、未选 Untouched 为 4。用同一次真实流程把原有文本设为字号 24、行高 150%，文本保持 Auto 尺寸，矩形及空白第二页不被排版编辑改写。[CanvasKit 键鼠及节点回执](after/canvas/receipts.ndjson) · [宽窗可编辑重开稿](after/canvas/1298-reopened.op) · [窄窗可编辑重开稿](after/canvas/820-reopened.op)
- Native 由真实 WidgetHostNative paint 和 Skia raster 验证点击命中、焦点、单步 Undo、滚动与第二套宽度状态。真实 Layers range 选到锁定的 Outline B 后，宽度没有命中、未写入、历史为零。保存重开走 Host 菜单意图、共享格式和实际宿主替换，测试提供临时路径。不是 OS 实窗或读屏验收。[宿主原始回执](after/skia/receipts.ndjson) · [宽窗锁定](after/skia/1298-locked-width.png) · [窄窗锁定](after/skia/820-locked-width.png)
- R17 的共同 X／透明度和 R34 的文字字号／行高、范围、撤销及 Save/open 都复跑。R29 字面路径没有修改，并跑了 CanvasKit 边界和 Native Skia 的 Auto／显式行高矩阵。[测试回执](test-results.txt)

## 复跑

本地构建，需要 Node 22+、Chrome、wasm32 目标和与 Cargo.lock 匹配的 wasm-bindgen。以同样命令构建 `7df3e33b7` 的 bundle 后，可用 `observe` 生成基线。公网 Pen 步骤只在新建匿名空稿后断网进行输入。

```sh
out="$PWD/target/r38-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

node tools/replay-mixed-stroke-pen.mjs "$out/pen"
node tools/replay-mixed-stroke.mjs "$out/before" "$BASE_PKG" observe
node tools/replay-mixed-stroke.mjs "$out/canvas" "$out/pkg" verify
OPENPENCIL_R38_SKIA_DIR="$out/skia" cargo test --locked -p op-host-native \
  --features gl-host,bundled-design-fonts --test mixed_typography_workspace -- --nocapture
node tools/replay-text-inspector.mjs "$out/r17" "$out/pkg" verify
node tools/replay-mixed-inspector.mjs "$out/r34" "$out/pkg" verify
OPENPENCIL_R29_NAMED_INTER=1 OPENPENCIL_R29_NARROW=1 OPENPENCIL_R29_BATCH=r25-boundary \
  OPENPENCIL_R29_VERIFY=1 node tools/replay-auto-leading-product.mjs "$out/r29" "$out/pkg"
```
