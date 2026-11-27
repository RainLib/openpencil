# R25 固定输入的换行与测量对照

从 `d526be3b6` 复测 R21 的 [可编辑样稿](../fixtures/editor-text-sizing.op)，覆盖 I01 的文字单选和 ED-01 的编辑、撤销、保存重开。主样本是 `measure-text`，坐标 (68,97)，内容 `Studio notes`，字号 16，宽 72，自动高，间距未设。没有写字体族、字重或行高。对照组用相同内容和同一份仓内 Roboto Regular，显式字重 400，另测 W=92 的单行边界与 W=72 的显式 150%。没有另取 CJK 文本，现有复杂脚本回退未参与改动。

## 实测结果

主样本均为 1298×1029 CSS px、DPR 2、深色。原生是共享编辑宿主的实际 Skia raster，不是 OS 窗口。这里的 H 来自布局场景、Inspector、画布选框和切 Fixed Size 后写入文档状态的实际高度，未用裁剪图估算。

| 输入 | 匿名 Pen 已见 | CanvasKit 前 → 后 | Skia 宿主前 → 后 |
| --- | --- | --- | --- |
| 默认族，72，Auto | 两行，44 | 两行，42 → 38 | 有启动字体两行，38 → 38；独立无注册两行，32 → 38 |
| 同字节 Roboto，72，Auto | 未测 | 两行，42 → 38 | 两行，38 → 38 |
| 同字节 Roboto，72，150% | Pen 的原字体标签同为 Inter/Regular，150% 时 H=48，不是同字节控制组 | 两行，48 → 48 | 两行，48 → 48 |
| 同字节 Roboto，92，Auto | 未测 | **实际一行，选框 42 → 19** | 一行，19 → 19 |

默认样本的全视口截图可直接对照可见读数。[Pen 44](../editor-text-sizing-r21/pen/width-72-wrap.png) · [CanvasKit 42](before/browser/default-canvas.png) → [38](after/browser/default-canvas.png) · [Skia 裸测 32](before/skia/default-standalone.png) · [注册内置字后的 Skia 38](before/skia/default-desktop-bundles.png) → [38](after/skia/default-desktop-bundles.png)。核心错误在 W=92 更容易辨认，旧 Web 只有一行却冻结了两行的高度。[CanvasKit W=92 前](before/browser/same-roboto-fit-92-canvas.png) → [后](after/browser/same-roboto-fit-92-canvas.png) · [Skia W=92 前](before/skia/same-roboto-fit-92.png) → [后](after/skia/same-roboto-fit-92.png)。

Pen 只采用 R21 匿名空稿的可见观察，包括 W、H、两行、Inter/Regular 标签与显式 150% 的 H。标签不能证明实际字形、回退顺序、字体二进制或 44 的计算方式。本轮没有访问 Pen 应用、登录、上传文件或读取用户原稿。[R21 的公开参考回执](../editor-text-sizing-r21/pen/pen-sizing.ndjson)

## 复算数据与来源

下表以文档 px 记录实际画布 draw 调用。两行分别画 `Studio␠`、`notes`，␠ 是第一行的尾空格，X 都为 68。基线是绝对 Y，减 97 可得相对于文字原点的偏移。宽度是 advance，不是墨迹或选择框宽。

| 实际画布和输入 | 每行 advance | 每行基线 Y |
| --- | ---: | ---: |
| CanvasKit 默认，72，Auto | 50.890625 / 40.4375 | 109.800003 / 129 |
| Native 默认，72，Auto | 53.078125 / 42.1171875 | 112.46875 / 131.668747 |
| CanvasKit 同字节 Roboto，72，Auto | 50 / 39 | 111.84375 / 131.043747 |
| Native 同字节 Roboto，72，Auto | 49.53125 / 39.90625 | 111.84375 / 131.043747 |
| 同字节 Roboto，72，150%，两端 | 各自同上 | 114.46875 / 138.46875 |
| 同字节 Roboto，92，Auto，整行 `Studio notes` | Web 89 / Native 89.4375 | 两端 111.84375 |

- **字体解析。** OpenPencil 默认字段也显示 Inter/Regular，但这是 Inspector 的缺省标签，不是样稿的字体声明。实际画布请求 `system-ui`、400。原生的 paint 分发记录 `.AppleSystemUIFont` / `.SFNS-Regular`。浏览器走 Canvas2D 文字位图再合成进 CanvasKit，实测其 CSS shorthand、每行 advance 和位图基线。相同 shorthand 的独立 DOM span 被 Chrome 报为 `.SF NS` / `.SFNS-Regular`。这是旁证，不是 Canvas2D 的字体反射。Web 调用的画布默认 ascent 退到 `16 × 0.8`，所以它与原生系统字仍有基线和 advance 差。
- **同字节控制。** 已有 OFL `crates/op-host-native/assets/Roboto-Regular.ttf`。Web 从本地产品 asset bundle 实际注册这 35,408 字节，原生在隔离测试进程中先执行桌面自带字体的注册，再用该 TTF 注册，固定最高优先级。两端相同 glyph IDs 和 ascent −14.84375、descent 3.90625、leading 0，但 CanvasKit 宽度为整数，Skia 原生返回分数。SHA-256 为 `466989fd178ca6ed13641893b7003e5d6ec36e42c2a816dee71f87b775ea097f`。未增加远端字体请求，也未切换产品默认字体。
- **旧布局与画布不同。** CanvasKit 专业编辑在 `SceneBuildCache → op-pen-loader → LayoutEngine` 使用 `EstimateBackend`。对样本 W=72 和 W=92 都估为两行，Auto 是 `2 × (16 × 1.3) ≈ 41.6`，布局舍入成 42。已有 `BrowserMeasure` 的 CanvasKit `measureParagraph` 是另一路，样本在编辑画布上调用次数为 0。Skia 布局的同请求旁证 `SkiaMeasure` 裸跑给 Helvetica 及 32，补与产品启动一致的内置字体注册后给 Roboto 及 38。它独立于原生实际画布的 `system-ui`，原始回执保留两条路径，不拿 Paragraph 的 baseline 充当绘制坐标。
- **修复后的布局输入。** 在专业编辑画布，普通 ASCII、Regular upright、无 tracking/约束、明确固定整数 W、未存 H/lineHeight 的单样式文字，用端侧现有 paint advance 和同一个换行函数做 intrinsic height。自由布局的页面直子或固定尺寸 freeform Frame 内才参加。W=72 的绘制预算（含既有容差）是 `72 + ceil(72 × .05) = 76`，不足以容纳 Roboto 整行约 89 px，W=92 则足够。原画布 Auto 行距 `16 × 1.2 = 19.2` 没改，按行数给布局 `38.4` 或 `19.2`，经原有舍入成为 38 或 19。由适配器自己的树副本进 Taffy，不改画布绘制、文档字段或 Inspector 的读取模型。显式 150% 的两行仍为 `2 × 24=48`。

原始数据中有每行的 advance、baseline、同字节 glyph IDs、字体注册、真实 Undo 和截图。Native 的 `paragraphProbe` 是独立的布局旁证，`paintLines` 才是画布调用，`bounds` / `inspector` / `frozenHeight` 则来自同一实时宿主。[Web 前](before/browser/receipts.ndjson) · [Web 后](after/browser/receipts.ndjson) · [Skia 前](before/skia/receipts.ndjson) · [Skia 后](after/skia/receipts.ndjson)。

## 编辑回执与边界

Chrome 通过正常鼠标与键盘点击真实图层、切 Auto H、输入 W、切 Fixed，按一次 Undo 恢复同一 `fixed-width` 文本且没有 `height` 字段。原生直接通过共享宿主 paint、hit、key 路走同样操作。W=92 的 Web 实际 Save 得到 H=19 的固定稿，Undo 一次后再 Save 得到不含 H 的 Auto H 稿，实走 Open file 和脱离 daemon 后再 Save 下载，旁层和第二页都不变。[固定落盘](after/browser/same-roboto-fit-92-fixed.op) · [撤销后落盘](after/browser/same-roboto-fit-92-auto.op) · [重开下载](after/browser/same-roboto-fit-92-reopened.op)

原版 R17 和 R21 在 1298×1029 及 820×700、DPR 2 重跑。通过两宽 Tab/Esc、混选、真实单步 Undo、可编辑 Save/重开。R21 保存显式比例再清回 Auto 的独立路径也仍通过。[实际检查输出](test-results.txt) · [R17 Web](regressions/r17-web.ndjson) · [R21 Web 宽窗](regressions/r21-web-1298.ndjson) · [R21 Web 窄窗](regressions/r21-web-820.ndjson) · [窄窗实拍](regressions/r21-web-820-wrap.png) · [R17/R21 Skia](regressions/r17-r21-skia.ndjson)。

这一改动消除了本例 Web 选框与实际行数的差，也消除了 Skia 裸测的默认 Paragraph 字体对这类选框的影响。**不是 Pen 1:1。** 默认 Auto 仍为 38 对 44，系统回退字的端侧基线也仍有差。富文本、非 ASCII、混合样式、表达式和变量、自动布局、响应式、预览/导出及其他文字增长模式不走新路径。没有测试 OS 实窗、物理输入法候选、辅助读屏或其它设备的系统字库。

## 复跑

仓根执行，需 Chrome、Node、wasm32 目标与 Cargo.lock 对应的 wasm-bindgen。Web 回放只用一次性 profile、仓内临时样稿和回环 daemon。度量工具只给工作目录外的构建副本加只读记录点，不改 CanvasKit 桥源码、输入或字体。

```sh
out="$PWD/target/r25-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

node tools/replay-text-metrics.mjs "$out/canvas" "$out/pkg" verify
node tools/replay-text-inspector.mjs "$out/r17" "$out/pkg"
node tools/replay-text-sizing.mjs "$out/r21" "$out/pkg"
OPENPENCIL_R25_VERIFY=1 OPENPENCIL_R25_SKIA_DIR="$out/skia" \
  cargo test --locked -p op-host-native --features gl-host,bundled-design-fonts \
  --test text_metrics_probe -- --nocapture
OPENPENCIL_R17_SKIA_DIR="$out/r17-skia" OPENPENCIL_R21_SKIA_DIR="$out/r21-skia" \
  cargo test --locked -p op-host-native --features gl-host \
  --test text_inspector_workspace --test text_sizing_workspace -- --nocapture
cargo test --locked -p op-editor-core -p op-editor-ui -p op-pen-loader --lib
cargo test --locked -p op-host-web --features canvaskit
```

同一 Web 探针最后一个参数用 `observe`、并传入 `d526be3b6` 构建的 bundle 即可采前测而不强制新断言。要重测原生基线，可将单个 `text_metrics_probe.rs` 放进临时基线副本的同路径，不传 `OPENPENCIL_R25_VERIFY`。两条基线命令都可指向一次性输出目录。
