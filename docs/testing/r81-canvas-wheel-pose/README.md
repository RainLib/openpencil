# R81 · 比同一个镜头，再比较放映起始板

R81 还在合流 R79／R80 的正式包通过了同一严格门禁。 [同包回执](../r79-r80-release/README.md)

[对照结论](report.md) · [基线汇总](evidence/baseline.json) · [候选严格汇总](evidence/verified.json) · [基线原始回执](evidence/baseline-traces.tar.gz) · [候选原始回执](evidence/verified-traces.tar.gz)

使用 [同一个 A/C/B 可编辑稿](../r48-deck-fallback/east.op)。Pen 在匿名空白会话建三块板，先断网再写入。OpenPencil 实际从回环 daemon 打开独立副本。两端只取合成截图、可见 UI 和可信滚轮事件的实际交付数值。记录 CDP 输入与 DOM 收到的值，不假设 DPR 2 时它们相等。

从仓库根运行。旧包只在更新前取样。开发者不为复跑另建或复制 Rust 缓存，不必重建已经归档的参考和旧产品。

```sh
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r81.XXXXXX")
r69=docs/testing/r69-slides-framing
r81=docs/testing/r81-canvas-wheel-pose
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server"
for size in wide narrow; do
  node "$r69/pen-reference.mjs" "$proof/pen-$size" "$size" original --r81
  node "$r69/product-replay.mjs" "$PWD/target/web-package" "$proof/after-$size" "$size" original after --r81
done
```

也可以解压已有的参考与旧包回执，不用重做匿名 Pen 样稿，不用重编旧产品。分析器重新读取关键 PNG，核对浏览器实交付的输入、不可测边界、真选区、放映和退出。无 `--strict` 时只核对 Pen 与旧产品。

```sh
tar -xzf "$r81/evidence/baseline-traces.tar.gz" -C "$proof"
node "$r81/analyze.mjs" "$proof" --strict > "$proof/comparison.json"
CARGO_BUILD_JOBS=2 bash scripts/cargo-local-verify.sh test --locked --offline --release \
  -p op-host-web --no-default-features --features canvaskit --lib pan_tests
```

离线复算只需把 `baseline-traces.tar.gz` 与 `verified-traces.tar.gz` 解压到同一目录，运行 `--strict` 并与 `evidence/verified.json` 逐字节比较。 [正式包指纹](evidence/package.json)
