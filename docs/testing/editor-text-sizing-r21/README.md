# R21 · 文字自动尺寸与行高

从合流基线 `cb29fd291` 继续 I01 的文字单选与 ED-01 编辑回路。基线虽然已经切换 `textGrowth`，但 `Auto H` 把文本旧高 22 留在文件中，改 W 到 72 后仍以 72 × 22 的选框显示跨两行的文字。R21 让自动轴重新参与真实布局，把切为固定的轴冻结在当下的测量值。行高默认显示 `Auto`，显式值显示百分比，使用已有可省略的 `lineHeight`，不改渲染器或 schema。

## 实测对照

Pen 在单独的访客 Chrome profile 打开公开编辑器，确认空稿并离线后才用 Frame 和 Text 工具创建 `Studio notes`。1298 × 1029 CSS px、DPR 2、深色。没有打开已有稿、登录、读取内部状态或上传文件。产品回放用同主题的 loopback CanvasKit 和仓内 [可编辑副本](../fixtures/editor-text-sizing.op)。该副本额外有旁层矩形和第二页作为不变对照。

| 状态 | 匿名 Pen 1298 | OpenPencil 基线 1298 | OpenPencil R21 1298 |
| --- | --- | --- | --- |
| 初始 | [95 × 22，W/H 只读，行高 Auto](pen/auto-width-default.png) | [95 × 22，显示 120](before/1298-auto.png) | [95 × 22，显示 Auto](canvas/1298-auto.png) |
| Auto height 后 W=72 | [两行，H=44 只读](pen/width-72-wrap.png) | [仍为 H=22](before/1298-wrap.png) | [两行，H=42 只读](canvas/1298-wrap.png) |
| Fixed size | [W/H 可写，临时高 44 变为固定高](pen/fixed-size.png) | [仍由旧高 22 起步](before/1298-fixed.png) | [写入当时的高 42，随后手动改成 64](canvas/1298-fixed-64.png) |
| 行高与键路 | [150%](pen/line-percent-150.png)、[清空复位](pen/line-cleared.png) | [清空保留旧值](before/1298-line-empty-after-number.png) | [151% 方向键草稿](canvas/1298-line-arrow-draft.png)、[字号 Tab 后](canvas/1298-font-tab.png)、[文件重开](canvas/1298-reopened.png) |
| 820 × 700、DPR 2 | 未采 | [窄窗自动高度](before/820-wrap.png) | [窄窗自动高度](canvas/820-wrap.png)、[滚动后的 151% 草稿](canvas/820-line-arrow-draft.png)、[重开后的可编辑框](canvas/820-reopened.png) |

[Pen 原始可见字段、可信输入与几何](pen/pen-sizing.ndjson)。原参考的 Layout 标题在 y357，Dimensions 标题在 y382，W/H 输入在 y398，三个 Resizing 选项在 y467；Typography 标题在 y669，字号和行高分别在 y724、770。Auto width、Auto height、Fixed size 真正分别关闭双轴、仅关闭 H、开放双轴，固定尺寸继承实际高度，撤销可逐步退回。字号 16 时，在行高输入 `150%` 得到 150%，`32px` 得到 200%，裸 `28` 得到 175%。输入 `Auto` 或清空后回到 Auto。裸 `24` 的首个试探保留 Auto，不用这一例推断边界或内部存储协议。字号改为 24 后显式百分比仍保留，清空字号也没有重置字号。显式 150% 的 ArrowUp 草稿成为 151%，Enter 保留、Esc 丢弃；Auto 上的 ArrowUp 不写入数值。点击行高前缀只聚焦输入，本次没有出现单位菜单。

产品保留 R17 的分组、字体与真实对齐入口。R21 只在已有紧凑 Text 检查器实现所测语义，不添加参考中的 Create Component、flex 或按钮占位。Resize 不覆盖另外声明的 Fill/Hug 与尺寸表达式。绑定字体值未知时不猜像素换算，仍可输入比例或 Auto。旧稿没写 `textGrowth` 时不在编辑排版的同时改写旧尺寸。两软件的字体测量、组间距、按钮图案和布局仍不同。相同 W=72 的新高是 Pen 44、CanvasKit 42、原生 Skia 32，未宣称像素同版或字体字形等价。

## 产品回执

- [1298 CanvasKit](canvas/1298-receipts.ndjson) 和 [820 CanvasKit](canvas/820-receipts.ndjson) 都用真实按键、鼠标和文件菜单。两宽实际点 W/H 验证禁用与可写切换，固定尺寸写入现测高度，手动改 H=64 后回 Auto 释放数值尺寸。每一步用实际 Undo 和文档字段回查，空草稿或重复选中当前模式不会造历史。宽窗蓝框采样从 22.5 到 42.5 CSS px，文件固定高为 42。窄窗初始 14% 拟合下大小标签与框难分，证据采用可点击字段、真实写入和截图，不外推该采样。
- 两宽都保存 `fixed-width-height`、W=72、H=64 与 `lineHeight=1.5`，再重置 Auto 保存并确认 `lineHeight` 键确实省略。两次实际 Save 都返回 200。通过 File → Open file 重新打开刚保存的副本，核对无 Undo、同一可选 Text 与旁层，再从脱离 daemon 的实际打开件 Save 下载核对两页。R14 的保存旧快照守卫保持原样，Web 套件的快照身份测试通过。本次产品回放验证正常顺序的保存，不替代并发竞态专项验证。
- [Skia 宿主](skia/receipts.ndjson) 的两宽调用真实 raster Skia 与主机 paint、hit、wheel、key，核对 22→32→64 的布局/固定高、每次 Undo、行高 Auto 与 201% 草稿和焦点。没有测 OS 窗口、物理键鼠或 IME 候选。R17 原 CanvasKit 和原生用例及 R5/R7 浏览器烟测重新通过，既有证据未改。[R17 回归原始回执](r17-regression.ndjson)。本轮只验普通单样式文字，未实测匿名 Pen 窄窗、富文本与字体变体范围、读屏或登录态。

## 复跑

从仓根执行。需 Node、Chrome、本库的 wasm32 目标和与 `Cargo.lock` 匹配的 `wasm-bindgen`。每次回放只使用一次性 profile、临时 `.op` 和回环端口。

```sh
out="$PWD/target/r21-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"
node tools/replay-text-sizing-pen.mjs "$out/pen"
node tools/replay-text-sizing.mjs "$out/canvas" "$out/pkg"
node tools/replay-text-inspector.mjs "$out/r17" "$out/pkg"
python3 scripts/r5-inspector/replay.py --daemon target/debug/op-host-web-server \
  --bundle "$out/pkg" --out "$out/r5-r7"
OPENPENCIL_R21_SKIA_DIR="$out/skia" cargo test --locked -p op-host-native \
  --features gl-host --test text_sizing_workspace --test text_inspector_workspace -- --nocapture
cargo test --locked -p op-editor-core -p op-editor-ui --lib
cargo test --locked -p op-host-web --features canvaskit
```

已有 `cb29fd291` CanvasKit bundle 时，`node tools/replay-text-sizing.mjs "$out/before" BASELINE_BUNDLE observe` 重放前测。[测试汇总](test-results.txt)。

合流复跑会保留实际文件菜单保存的两种 `.op` 和重开后的实际浏览器下载，文件名为 `*-explicit-line-height.op`、`*-auto-line-height.op` 和 `*-reopened.op`。检查两页和旁层均保留，且 Auto 文件没有 `lineHeight` 键。
