# R29 · Auto 行高与绘制基线

从 `dfc9162e3` 复测 ED-01。R25 的 Pen 离线参考 `Studio notes` 在 W=72、16 px、Auto 时是两行、H=44。此次先让匿名空稿经普通 Text 工具成功加载公开 Inter TTF，再离线取样，同一输入 H=38。离线新开并阻止字体加载时仍能复现 44，而且公开界面会报告 Inter 加载失败。**44 是观测到的离线回退态，不是正常 Inter 的默认规则。** [冷启动截图](pen/cold/16-r25-72-auto.png) · [成功加载后截图](pen/warm/16-r25-72-auto.png) · [公开字体加载失败提示](pen/local-font-path.png)

## 可复算的规则

1298×1029 CSS px、DPR 2、深色。每种尺寸都实走 1、2、3 行。硬换行把实际换行符输入同一个文字层，W=210；软换行以空格分隔相同的 `Studio`，W 分别为 54、72、108。另保留 `Studio notes` W=72。公开检查器的 H 是只读数字。重复字形的原始黑像素行和蓝色选区线条各自记录，不把字形墨迹最高处当字母基线。

| 字号 | 冷离线 Pen Auto H，1/2/3 行 | 已加载 Inter 的 Pen Auto H | 同字节产品前 → 后（Web/原生） | 150% H，不变 |
| --- | --- | --- | --- | --- |
| 12 | 16 / 32 / 48 | 15 / 30 / 45 | 14 / 29 / 43 → 15 / 30 / 45 | 18 / 36 / 54 |
| 16 | 22 / 44 / 66 | 19 / 38 / 57 | 19 / 38 / 58 → 19 / 38 / 57 | 24 / 48 / 72 |
| 24 | 33 / 66 / 99 | 29 / 58 / 87 | 29 / 58 / 86 → 29 / 58 / 87 | 36 / 72 / 108 |

公开 TTF 的 `head.unitsPerEm=2048`，`hhea` 的 ascent、descent、lineGap 分别是 `1984/-494/0`。字面度量以字号缩放后，**先各自取整首基线与单行高，再将单行高乘以实际行数**。例如 12 px 时为 `round(12×1984/2048)=12` 与 `round(12×2478/2048)=15`，三行的 H=45，文字下方蓝线的首像素行偏移为 12、27、42 CSS px。16 px 是 16、35、54，24 px 是 23、52、81。19 个主矩阵 Auto 案例与 20 个补测字号案例均符合高度算式。可归档截图中 14 个 Auto 案例的逐行蓝线从对应整数位置开始，在 DPR 2 下有两排像素。显式 150% 仍是字号乘 1.5，不走这个 Auto 规则。[Pen 冷启动回执](pen/cold/pen-leading.ndjson) · [暖启动回执](pen/warm/pen-leading.ndjson) · [暖启动补测](pen/warm-extra/pen-leading.ndjson) · [逐行蓝线扫描](pen/guides.ndjson)

## 字体身份与对照边界

- Pen 中可见标签都是 Inter / Regular，但标签不是字体证明。独立 Chrome guest profile 在联网时只通过空稿 Text 工具让公开字体正常加载。已完成的 Inter TTF 请求是 public font `Fetch`，HTTP 200，874,708 bytes，SHA-256 为 `0be2399ea925f1f83ff974764761da9860ec50742ed29a5d4c1ffd0c5c7ac3a8`。另有不同哈希的 WOFF2 请求，不用它来认定编辑画布的字面。确认 TTF 完成后断网再跑矩阵。同字号下渲染和 H 都跟着加载态变化。没有访问 Pen 文档私有状态或把下载来源等同于可证明的内部变量实例。[公开字体回执](pen/warm/pen-leading.ndjson)
- **同字节对照是单列的实验，不是默认字体映射。** 测试专用的 OpenPencil 临时 bundle 将刚才收到的字节交给原有 Inter 注册路径，回执记录注册的 SHA-256 和每行真正的 `bundled:inter` paint 选择。Native 将相同字节通过现有导入接口装入隔离测试进程。此 TTF 不进入仓库，产品原有字体文件与远端请求未改。仓内 Inter-VF 与公开 TTF 哈希不同，已有的 OpenType 垂直度量相同。另用没有替换字体资产的真实 CanvasKit bundle 在 820×700、DPR 2 复测 Inter。
- 匿名 Pen 的 Custom Fonts 入口确实可弹本地文件选择器，但本次 headless 选择器没有返回可用的输入节点，没有成功导入仓内 Roboto，不宣称 Pen/产品 Roboto 同版。没有上传字体、登录、读取现有用户稿或调用付费功能。[文件选择器原始回执](pen/local-font-path.json)

## 变更和验证

只在 R25 已限界的专业画布路径上，为**实际解析到 Inter 常规字面的单样式 ASCII、固定整数宽、Auto 高且 Auto 行距**提供已测行盒。拿不到可靠字面度量时沿用原行为。Loader 仍用真实绘制 advance 找换行，行盒只进本页的临时布局和 paint/caret 上下文，不写 `.op` 的 `height` 或 `lineHeight`。显式比例、未指定族的 system-ui、Roboto、富文本、CJK、自动布局、Figma 原尺寸、预览和导出保留旧路径。R25 的 W=92 Roboto 仍是一行、H=19。

同字节 CanvasKit 的 Auto 三行实际画布 baseline 已分别成为 `[12,27,42]`、`[16,35,54]`、`[23,52,81]`，和 Pen 蓝线采样位置相符。真实 Native Skia raster 的三行间距同为 15、19、29。两个引擎的黑像素外形仍可能相差 0.5–1 CSS px，本轮不把蓝线、光学字号、字体提示、或系统回退字形当作像素同版。原来的未指定字体 W=72 仍是 H=38，Web fallback 的首基线和 Native 实际系统字形也没有被强行对齐。

- [CanvasKit 同字节前](before/canvas/receipts.ndjson) → [同字节后](after/canvas/receipts.ndjson) · [画布截图前](before/canvas/16-soft-3-auto-canvas.png) → [后](after/canvas/16-soft-3-auto-canvas.png) · [原装 Inter 窄窗](after/canvas-stock-narrow/receipts.ndjson)
- [Native Skia 同字节前](before/skia/receipts.ndjson) → [同字节后](after/skia/receipts.ndjson) · [宿主实拍前](before/skia/16-soft-3-auto-skia.png) → [后](after/skia/16-soft-3-auto-skia.png)
- Web 和 Native 都实际选文本、切 Fixed 验证 H、一次撤销恢复无 H 的 Auto 记录，并经字号样稿的真实行距输入写入 150%、保存、一次撤销、再保存和重开。Web 用真实文件选择器并再次 Save 下载，Native 用实际菜单意图、测试局部文件路径、共享文档格式和真实宿主 Open 替换，未操作 OS 文件选择器。保存后第二页不变。[Web 落盘](after/canvas/leading-explicit.op) · [Web 重开](after/canvas/leading-reopened.op) · [Native 落盘](after/skia/leading-explicit.op) · [Native 重开](after/skia/leading-reopened.op)
- [测试回执](test-results.txt)。包含 R17/R21 宽窄窗回归和 R25 原始 CanvasKit/Skia 样稿。原生是共享 Skia 宿主，不是 OS 实窗。未测物理 IME、读屏、Pen 登录态或其他字体的 Auto 规则。

## 复跑

从仓根执行。脚本只操作一次性的浏览器 profile、合成稿、临时测量字节和本地 daemon。需要 Node、Chrome、wasm32 目标和 Cargo.lock 对应的 wasm-bindgen。

```sh
out="$PWD/target/r29-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

node tools/replay-auto-leading-pen.mjs "$out/pen-cold"
OPENPENCIL_R29_WARM_INTER=1 OPENPENCIL_R29_FONT_BYTES_DIR="$out/public" \
  node tools/replay-auto-leading-pen.mjs "$out/pen-warm"
OPENPENCIL_R29_WARM_INTER=1 OPENPENCIL_R29_EXTENDED=1 \
  node tools/replay-auto-leading-pen.mjs "$out/pen-warm-extra"
node tools/replay-auto-leading-guides.mjs "$out/pen-warm" "$out/pen-warm-extra"

font=$(find "$out/public" -name '*.ttf' -type f -print -quit)
OPENPENCIL_R29_PUBLIC_INTER="$font" OPENPENCIL_R29_VERIFY=1 \
  node tools/replay-auto-leading-product.mjs "$out/canvas" "$out/pkg"
OPENPENCIL_R29_PUBLIC_INTER="$font" OPENPENCIL_R29_VERIFY=1 OPENPENCIL_R29_SKIA_DIR="$out/skia" \
  cargo test --locked -p op-host-native --features gl-host,bundled-design-fonts \
  --test auto_leading_matrix -- --nocapture
OPENPENCIL_R29_NAMED_INTER=1 OPENPENCIL_R29_NARROW=1 OPENPENCIL_R29_BATCH=r25-boundary \
  OPENPENCIL_R29_VERIFY=1 node tools/replay-auto-leading-product.mjs "$out/canvas-stock" "$out/pkg"
node tools/replay-text-metrics.mjs "$out/r25" "$out/pkg" verify
node tools/replay-text-sizing.mjs "$out/r21" "$out/pkg"
node tools/replay-text-inspector.mjs "$out/r17" "$out/pkg"
```

已归档的数据可直接运行 `python3 tools/check-auto-leading-evidence.py` 复算高度、蓝线、两端 paint 和 R25 边界。

基线回放传入 `dfc9162e3` 的 bundle 并省略 `OPENPENCIL_R29_VERIFY`。本目录只归档部分场景图片，完整截图可在回放中按案获取。Pen 的公网字体可随版本改变，需要以本次捕获的 SHA-256 和真实面板状态为准，不混用版本。
