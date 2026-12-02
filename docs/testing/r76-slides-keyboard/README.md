# R76 · 编辑态 Slides 的方向键、选择和焦点

[结果、差异与限制](report.md) · [逐步对照](evidence/summary.json) · [原始回执](evidence/traces.tar.gz)

从仓库根运行。参考稿为全新匿名 Pen，空稿建立后先断网，再用可见工具创建
[A/C/B](../r48-deck-fallback/east.op) 及 [竖幅](../r69-slides-framing/portrait.op)。滚动留出
[long.op](long.op) 只追加 D–K，Pen 重建以及 CanvasKit、Skia 打开时使用同一几何。三个 CSS
视口为 1298×1029、820×900、1044×765，均 DPR2。产品用本机独立 daemon、独立浏览器
profile、一次性 `.op` 副本。实测复用了 R73 的 release 缓存，构建标记为
`7dc204563`，到 `b91b90da1` 之间只变了证据及测试。以下不需登录，不连接用户原稿。

## 浏览器重跑

```sh
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r76.XXXXXX")
r69=docs/testing/r69-slides-framing
r76=docs/testing/r76-slides-keyboard
stage=docs/testing/r32-presentation-camera/stage.sh
base=/absolute/path/to/local-b91b90da1-checkout
bash "$stage" "$proof/site-base" "$base"
bash "$stage" "$proof/site-candidate"

# An already-built integrated R68-aware daemon also works for both sites.
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/debug/op-host-web-server"
for lane in original-wide original-narrow portrait-holdout long-narrow; do
  size="${lane#*-}"; shape="${lane%-*}"
  node "$r69/pen-reference.mjs" "$proof/pen-$lane" "$size" "$shape" --r76
  node "$r69/product-replay.mjs" "$proof/site-base/pkg" "$proof/before-$lane" "$size" "$shape" before --r76
  node "$r69/product-replay.mjs" "$proof/site-candidate/pkg" "$proof/after-$lane" "$size" "$shape" after --r76
done
node "$r76/analyze.mjs" "$proof" >"$proof/summary.json"
```

`keyboard.json` 区分真实键按下和抬手、焦点元素、匹配 `:focus-visible`、行选择、
可见列表内容、显式的 Pen Inspector 字段、画布像素包络、产品 REST 镜像和文档版本。
它不读取 Pen 私有数据。`complete.json` 另存渲染和绑定文件证据。测试会用同一合成稿
观察旧路径的 nudge 和一次 Undo。它只在临时副本上发生，不保存源稿。新路径的
按键前后哈希、版本相等在 `analyze.mjs` 独立断言。

## 相邻回归

```sh
OPENPENCIL_R60_NATIVE_OUT="$proof/native" \
  cargo test --locked --offline -p op-host-native --features gl-host \
    --test r60_slides_rail -- --nocapture
cargo test --locked --offline -p op-editor-ui --lib slides_panel
cargo test --locked --offline -p op-host-native --features gl-host --test r48_deck_fallback
OPENPENCIL_R66_MODE=r76 bash docs/testing/r72-slides-escape/run-controls.sh \
  "$proof/site-candidate" "$proof/controls" 19476 19477

# Reuse the R73 Pen/before captures and rerun its candidate click/control traces.
mkdir "$proof/r73"
tar -xzf docs/testing/r73-slides-camera/evidence/traces.tar.gz -C "$proof/r73"
for lane in original-wide original-narrow portrait-holdout; do
  mv "$proof/r73/after-$lane" "$proof/r73/prior-after-$lane"
  node "$r69/product-replay.mjs" "$proof/site-candidate/pkg" "$proof/r73/after-$lane" \
    "${lane#*-}" "${lane%-*}" after --r73
done
node docs/testing/r73-slides-camera/check-browser.mjs "$proof/r73" >"$proof/r73-summary.json"
```

R66 的 `r76` 仅用于验证新方向键之后仍可拖排、一次 Undo、选择 PDF、Play 和长列表。
在原 R66/R73 版本上复跑历史键路仍用默认 `verify`。Native 是实际宿主输入和 2x
Skia raster，不声称测试物理窗口或系统屏幕阅读器。

```sh
mkdir "$proof/raw"
tar -xzf "$r76/evidence/traces.tar.gz" -C "$proof/raw"
node "$r76/analyze.mjs" "$proof/raw" >"$proof/recomputed.json"
cmp "$proof/recomputed.json" "$r76/evidence/summary.json"
python3 docs/testing/r72-slides-escape/check-play.py "$proof/raw/controls/play" >"$proof/recomputed-play.json"
cmp "$proof/recomputed-play.json" "$r76/evidence/play-summary.json"
```

R73 的原始候选对照在 `raw/r73/after-*`。可把这三目录的 JSON 与 PDF 覆盖到
R73 原始包的对应 `after-*` 目录，再用原 `check-browser.mjs` 重算 R73 摘要。
