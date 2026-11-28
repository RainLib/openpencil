# R77 · Slides 图卡选中、悬停与镜头

[结论与边界](report.md) · [参考及基线](evidence/baseline.tar.gz) ·
[旧候选原始截图、状态和事件](evidence/first-candidate.tar.gz) ·
[旧候选复算结果](evidence/first-candidate.json) ·
[合流严格通过](evidence/verified-candidate.json) · [最终发布包回执](evidence/verified-web-package.json)

用 R69/R76 同一份 [A/C/B](../r48-deck-fallback/east.op)、[竖幅](../r69-slides-framing/portrait.op)
和 [11 板](../r76-slides-keyboard/long.op)。匿名 Pen 空板先断网，再由可见工具重建；
浅色通过实际 Settings → Light 切换，媒体偏好本身不等于切换。产品走临时 `.op`
和回环文件 daemon。所有图片为真实浏览器合成截图，不从设计 token 生成。

## 重放

从仓库根运行。复用合流侧 release 包和 daemon，不新建 Cargo target。
参数是实际提供 `op_host_web_bg.wasm` 的目录，不是它的父目录。保留既有的
匿名参考与基线归档即可，不必重跑这两侧或重新构建旧产物。

```sh
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r77.XXXXXX")
r69=docs/testing/r69-slides-framing
r77=docs/testing/r77-slide-card-visual
export OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/integrated/target/release/op-host-web-server
after=/absolute/path/to/integrated/target/web-package
tar -xzf "$r77/evidence/baseline.tar.gz" -C "$proof"
for lane in original-wide original-narrow portrait-holdout long-narrow light-narrow; do
  shape="${lane%-*}"
  export R77_THEME=dark
  if [[ "$shape" == light ]]; then shape=original; export R77_THEME=light; fi
  node "$r69/product-replay.mjs" "$after" "$proof/after-$lane" "${lane#*-}" "$shape" after --r77
done
node "$r77/analyze.mjs" "$proof" --strict-hover-exit >"$proof/summary.json"
```

当候选包含 R81 像素滚轮响应时，在 `--strict-hover-exit` 后加 `--match-canvas-wheel`。
R77 归档仍使用原参数保留历史回执。新模式保持色值、重绘、焦点和拖排的断言，
但无选区启动需匹配 Pen 经同一滚轮输入后实际打开的画板。 [R81 独立光学控制](../r81-canvas-wheel-pose/report.md)

候选的浅色和暗色焦点都按实际像素核对。回放区分鼠标移动、按下、抬起、
拖持、撤销和真实键事件，另存画板边界、可见行、选区及 REST 镜像。比较
拖排时分 UI 当下顺序和文件 actor 发布顺序，等待发布后才发送一次 Undo。
重测参考可运行同参数形态的
`node "$r69/pen-reference.mjs" "$proof/new-pen-$lane" "${lane#*-}" "$shape" --r77`。

压缩包内真实 PNG 和 JSON 可以离线复算。旧候选缺少“第一次移出立即重绘”，
因此只对这个归档去掉严格参数。随包记录 `first-strict.stderr` 的预计失败。

```sh
mkdir "$proof/raw"
tar -xzf "$r77/evidence/baseline.tar.gz" -C "$proof/raw"
tar -xzf "$r77/evidence/first-candidate.tar.gz" -C "$proof/raw"
node "$r77/analyze.mjs" "$proof/raw" >"$proof/recomputed.json"
cmp "$proof/recomputed.json" "$r77/evidence/first-candidate.json"
```

如果只有参考和基线回执，则使用 `evidence/baseline.tar.gz`，给分析命令加
`--reference-only` 并对比 `evidence/baseline.json`。不把旧包当成候选。

## 同口径包大小及合流 Native 验证

[固定包回执](evidence/web-package-receipt.json) 包含这轮实际播放的 WASM SHA。
独立工作树未运行新的 Binaryen 或 Native 作业。需要复算大小时，以下仅用于
根工作树已生成、未经 `wasm-opt` 的 post-bindgen 输入，不能用 canonical 优化成品
再次运行 `--converge` 代替同口径取证。

```sh
export R77_WASM_OPT=/absolute/path/to/cached/binaryen-version_123/bin/wasm-opt
bash "$r77/bundle-size.sh" /absolute/path/to/raw/op_host_web_bg.wasm "$proof/size"
```

该命令复用正式门禁的 Binaryen 版本、特性和压缩参数。合流侧复用固定 target，
按下列命令串行验 Native 的 Slides 全组。测试走真实 Native 宿主和 2x Skia raster，
仍不等于操作系统真实窗口或读屏。

```sh
CARGO_BUILD_JOBS=2 bash scripts/cargo-local-verify.sh test --locked --offline --release \
  -p op-host-native --features gl-host,bundled-design-fonts --test r60_slides_rail
```
