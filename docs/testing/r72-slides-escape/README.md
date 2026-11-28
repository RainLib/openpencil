# R72 · 编辑态 Slides 图卡的 Esc

**保持现有产品行为。** Pen 和 OpenPencil 对稳定图卡焦点下的 Esc 都只清选，
不做第二次取景。R69 记录的 156%／60% 来自另一个阶段，即点击重取景尚未
结束时清选。这不是普通 Esc 的第二个镜头。本轮没有添加计时窗口，没有改变
编辑器、选区镜像或放映返回。

[实测与适用边界](report.md) · [几何、焦点与事件摘要](evidence/summary.json) ·
[可重算原始回执](evidence/traces.tar.gz)

## 复跑

从仓库根目录执行。基线 `9001e6c48`，R72 没有产品代码差异，所以只需要
一个 release stage。使用已有离线 Cargo、wasm-bindgen 与字体缓存。
Chrome 每组都用新 profile。Pen 只打开匿名空稿，确认没有既有图层后离线创建
[原 A/C/B 合成板](../r48-deck-fallback/east.op)或
[竖板负控](../r69-slides-framing/portrait.op)。如果公开匿名入口不可用，
停止该组，不登录或换用用户稿。

```sh
root="$(mktemp -d "${TMPDIR:-/tmp}/op-r72.XXXXXX")"
r69=docs/testing/r69-slides-framing
r72=docs/testing/r72-slides-escape
bash docs/testing/r32-presentation-camera/stage.sh "$root/site-base"
cargo build --locked --offline -p op-host-web-server

for lane in original-wide original-narrow portrait-wide portrait-narrow portrait-holdout; do
  size="${lane#*-}"
  shape="${lane%-*}"
  node "$r69/pen-reference.mjs" "$root/pen-$lane" "$size" "$shape" --r72
  node "$r69/product-replay.mjs" "$root/site-base/pkg" "$root/product-$lane" "$size" "$shape" before --r72
done
for size in wide narrow; do
  node "$r69/pen-reference.mjs" "$root/sweep-original-$size" "$size" original --r72-sweep
done
node "$r72/analyze.mjs" "$root" >"$root/summary.json"
node "$r72/film-optics.mjs" "$root" >"$root/film.json"
```

常规组分别测稳定点选、同一图卡已无选区的二次 Esc、真实轮盘平移／捏合缩放、
Inspector 显隐、切换焦点、名称输入、PDF 关菜单和 Play 返回。
相位组在每次输入前重置同一个 C，再重复 C 或切到不同位置的 A/B，记录真实
mouseup 到 keydown 的时间。rAF 旁路只读可见缩放标签和可访问选区。采用
独立录屏组验证合成画面确实变化，录屏不开在无录屏的延迟扫描中。记录的软件
帧和输入交付不代表屏幕扫描或 Pen 的私有动画计时。

## 原路径回归

```sh
OPENPENCIL_R60_NATIVE_OUT="$root/native" OPENPENCIL_R48_NATIVE_OUT="$root/native-blank" \
  cargo test --locked --offline -p op-host-native --features gl-host \
    --test r60_slides_rail --test r48_deck_fallback -- --nocapture
cargo test --locked --offline -p op-editor-ui --lib widgets::slides_panel_flow
bash "$r72/run-controls.sh" "$root/site-base" "$root/controls" 19472 19473
```

最后一条串行跑已有的 R15、R66、R68、R54，两个端口须空闲。服务仅监听
loopback，R68 的 Save/冷重开只写临时合成稿。Native 验证为真宿主输入路由和
2x Skia raster，不是 macOS 或 Windows 可见系统窗口。

仅重算已归档的原始回执不需要网络或重建产品。

```sh
mkdir "$root/raw"
tar -xzf "$r72/evidence/traces.tar.gz" -C "$root/raw"
node "$r72/analyze.mjs" "$root/raw" >"$root/recomputed.json"
cmp "$root/recomputed.json" "$r72/evidence/summary.json"
node "$r72/film-optics.mjs" "$root/raw" >"$root/film.json"
cmp "$root/film.json" "$r72/evidence/film.json"
python3 "$r72/check-play.py" "$root/raw/controls/play" >"$root/play.json"
cmp "$root/play.json" "$r72/evidence/play-summary.json"
```
