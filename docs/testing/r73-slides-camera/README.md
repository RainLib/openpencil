# R73 · 可打断的 Slides 点击取景

[结论与实测范围](report.md) · [CanvasKit 提交与几何](evidence/browser.json) ·
[Pen 合成像素曲线](evidence/pen-curves.json) · [原始回执](evidence/traces.tar.gz)

基线为 `53f6a327d`。只用匿名 Pen 离线空稿和相同的
[A/C/B 合成稿](../r48-deck-fallback/east.op)与
[竖幅稿](../r69-slides-framing/portrait.op)。使用已有 Cargo、wasm-bindgen、
字体及 CanvasKit 缓存。两个主尺寸为 1298×1029、820×900，竖幅留出尺寸为
1044×765，均为 CSS px 和 DPR2。Chrome 使用临时 profile，不登录。

## 浏览器

```sh
proof="$(mktemp -d "${TMPDIR:-/tmp}/op-r73.XXXXXX")"
r69=docs/testing/r69-slides-framing
r73=docs/testing/r73-slides-camera
stage=docs/testing/r32-presentation-camera/stage.sh
baseline=/absolute/path/to/local-53f6a327d-checkout
bash "$stage" "$proof/site-base" "$baseline"
bash "$stage" "$proof/site-final"

# Use the available integrated R68-aware daemon. Its protocol is unchanged.
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/debug/op-host-web-server"
for lane in original-wide original-narrow portrait-holdout; do
  size="${lane#*-}"
  shape="${lane%-*}"
  node "$r69/pen-reference.mjs" "$proof/pen-$lane" "$size" "$shape" --r73
  node "$r69/product-replay.mjs" "$proof/site-base/pkg" "$proof/before-$lane" "$size" "$shape" before --r73
  node "$r69/product-replay.mjs" "$proof/site-final/pkg" "$proof/after-$lane" "$size" "$shape" after --r73
done
node "$r73/pen-fit.mjs" "$proof" >"$proof/pen-curves.json"
node "$r73/check-browser.mjs" "$proof" >"$proof/browser.json"
```

两边都通过真实浏览器指针、按键和轮盘事件。Pen 补测按 R27 捕获整个 view
的低分辨率合成帧。产品采用 R58/R15 同一桥接观察入口加测着色板的 draw
rect，不创建第二个绘制回调。表中的合成帧时刻和提交时刻不是同一个量。

## 回归

```sh
OPENPENCIL_R73_NATIVE_OUT="$proof/native-r73" \
OPENPENCIL_R60_NATIVE_OUT="$proof/native-r69" \
OPENPENCIL_R48_NATIVE_OUT="$proof/native-r54" \
  cargo test --locked --offline -p op-host-native --features gl-host \
    --test r60_slides_rail --test r48_deck_fallback -- --nocapture
cargo test --locked --offline -p op-editor-core --lib slide_camera
cargo test --locked --offline -p op-editor-ui --lib widgets::slides_panel_flow
bash docs/testing/r72-slides-escape/run-controls.sh "$proof/site-final" "$proof/controls" 19472 19473
```

回归脚本仅用独立 loopback 端口和临时稿。R54 的脚本支持复用上面的 daemon，
避免重建另一个大型 native binary。新宿主断言为真实 native 路由叠加 2x
Skia raster，不声称是系统实窗。

## 从归档重算

```sh
mkdir "$proof/raw"
tar -xzf "$r73/evidence/traces.tar.gz" -C "$proof/raw"
node "$r73/check-browser.mjs" "$proof/raw" >"$proof/recomputed-browser.json"
cmp "$proof/recomputed-browser.json" "$r73/evidence/browser.json"
node "$r73/pen-fit.mjs" "$proof/raw" --retained >"$proof/recomputed-pen.json"
cmp "$proof/recomputed-pen.json" "$r73/evidence/pen-retained.json"
python3 docs/testing/r72-slides-escape/check-play.py "$proof/raw/controls/play" >"$proof/recomputed-play.json"
cmp "$proof/recomputed-play.json" "$r73/evidence/play-summary.json"
```

归档包括全部脚本的信号回执、全部 Pen 输入和合成帧时间戳，以及保留的若干
完整 PNG 帧序列。全量光学摘要另存。未归档的 PNG 序列可由匿名回放重采。
