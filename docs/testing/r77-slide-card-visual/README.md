# R77 · Slides 图卡选中、悬停与镜头

[结论与边界](report.md) · [参考及基线数据](evidence/baseline.json) · [原始参考及基线](evidence/baseline.tar.gz)

用 R69/R76 同一份 [A/C/B](../r48-deck-fallback/east.op)、[竖幅](../r69-slides-framing/portrait.op)
和 [11 板](../r76-slides-keyboard/long.op)。匿名 Pen 空板先断网，再由可见工具重建；
浅色通过实际 Settings → Light 切换，媒体偏好本身不等于切换。产品走临时 `.op`
和回环文件 daemon。所有图片为真实浏览器合成截图，不从设计 token 生成。

## 重放

从仓库根运行。优先复用已稳定的两个 release 包和 daemon，不新建 Cargo target。
如需编译，在各对应版本的固定 `target/` 上按 R32 脚本正常暂存。

```sh
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r77.XXXXXX")
r69=docs/testing/r69-slides-framing
r77=docs/testing/r77-slide-card-visual
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/debug/op-host-web-server"
before=/absolute/path/to/b8353658d/site
after=/absolute/path/to/r77/site
for lane in original-wide original-narrow portrait-holdout long-narrow light-narrow; do
  shape="${lane%-*}"
  export R77_THEME=dark
  if [[ "$shape" == light ]]; then shape=original; export R77_THEME=light; fi
  node "$r69/pen-reference.mjs" "$proof/pen-$lane" "${lane#*-}" "$shape" --r77
  node "$r69/product-replay.mjs" "$before/pkg" "$proof/before-$lane" "${lane#*-}" "$shape" before --r77
  node "$r69/product-replay.mjs" "$after/pkg" "$proof/after-$lane" "${lane#*-}" "$shape" after --r77
done
node "$r77/analyze.mjs" "$proof" >"$proof/summary.json"
```

候选的浅色和暗色焦点都按实际像素核对。回放区分鼠标移动、按下、抬起、
拖持、撤销和真实键事件，另存画板边界、可见行、选区及 REST 镜像。比较
拖排时不靠焦点或按下状态推定已经改序。压缩包内原始 PNG 和 JSON 也可单独复算。

```sh
mkdir "$proof/raw"
tar -xzf "$r77/evidence/traces.tar.gz" -C "$proof/raw"
node "$r77/analyze.mjs" "$proof/raw" >"$proof/recomputed.json"
cmp "$proof/recomputed.json" "$r77/evidence/summary.json"
```

如果只有参考和基线回执，则使用 `evidence/baseline.tar.gz`，给分析命令加
`--reference-only` 并对比 `evidence/baseline.json`。不把旧包当成候选。

## 同口径包大小及合流 Native 验证

```sh
export R77_WASM_OPT=/absolute/path/to/cached/binaryen-version_123/bin/wasm-opt
bash "$r77/bundle-size.sh" "$before/pkg/op_host_web_bg.wasm" "$proof/base-size"
bash "$r77/bundle-size.sh" "$after/pkg/op_host_web_bg.wasm" "$proof/after-size"
```

此命令不编译 Rust，只对已存在的 release、post-bindgen 输入使用正式门禁同一
Binaryen 版本、特性和压缩参数。两个产品截图组用这些输入对应的同一构建。
本轮不新增 Native 构建。合流侧固定 target 与 compact profile 可串行运行
`cargo test --locked --offline -p op-host-native --features gl-host --test r60_slides_rail r77_card_visual`。
该测试走真实 Native 宿主和 2x Skia raster，仍不等于操作系统真实窗口或读屏。
