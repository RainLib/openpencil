# R78 · Wasm 预算复测及独立打包备选

基线 `be004e5d90aa5ad5f3109af883450c9401919e2a`，包含 R73 和 R75。**没有选中生产源码修复，该基线单次 `-Oz` 仍超 4,426 B。** 使用同一输入另测 `-Oz --converge` 时，包为 6,284,993 B，离相同 6,291,456 B 上限还有 6,463 B。这是分支当时的独立打包实验，没有改生产源码、构建 profile、门槛、引擎或默认优化参数。

合流提交 `af9787294` 随后把 `-Oz --converge` 接入正式的 [构建脚本](../../../tools/check-wasm-bundle.sh)。本机运行正式脚本得到同一个 R75 Wasm 与 6,284,993 B gzip，R76 合流包为 6,285,338 B，两者均保持 0 个 `env.*` 导入和原门槛。正常产品的本地 Chrome smoke 已通过，未运行 Linux CI 或部署。

## 保持同一口径的源码实验

Apple Silicon macOS 上以 `rustc 1.94.1`、`wasm-bindgen 0.2.117`、Binaryen 123 构建和验证。候选使用实际 `wasm32-unknown-unknown` + `canvaskit` Rust release，再对 staged `op_host_web_bg.wasm` 运行现有验证脚本的 `-Oz`、默认 `gzip -c` 和 0 个 `env.*` import 检查。R73 行为对照为 `3257666ce` 的合流回执。R75 staged 输入的重测与合流回执 SHA 和大小都相同。

| 实际产物 | `-Oz` 后未压缩 B | gzip B | 比上限 |
| --- | ---: | ---: | ---: |
| R73 合流 | 17,849,602 | 6,284,350 | −7,106 |
| R75 合流 `be004e5d9` | 17,865,722 | 6,295,882 | +4,426 |
| 共享字段与区段高度 | 17,861,945 | 6,294,046 | +2,590 |
| 再分离焦点目标，向共享调用收敛 | 17,862,930 | 6,294,006 | +2,550 |
| 再共享三个 Path 区段的语义画布位置 | 17,863,373 | 6,294,648 | +3,192 |

R73 到 R75 的优化后 Wasm 增长 16,120 B，其中 Code section 增长 15,994 B，Data section 只增 112 B。这是直接按产物区段读出的归因，不把压缩差按比例归给某个 Rust 函数。第一版让已有 Path 资格、Position/Dimensions 高度、Opacity 读取复用，避免为了未改字段重做 Inspector 快照或为了一个焦点构造整列命中矩形。第二版再让动作只读取必要字段，给 Wasm 事件调度共享焦点目标调用。第三版再让 Context、Alignment、Appearance 共用裁剪和可访问性几何，但体积反而高于第二版。三份产物均无 `env.*` import，最好的源码实验只回收 1,876 B，仍不够。

第一版实际通过双宽 release CanvasKit 的 R75 编辑/冷开、272 项属性面板和 25 项真实 Native/文件测试。第三版的 25 项同类 Native/文件测试也通过，但后续属性面板重编在磁盘约束调整时被中断，未计为通过。两组 Native 各 15 份旧输出和整合基线的对应原件仍完全相同。三者都不进入生产分支，实验片段和收据留在本工作树目标目录。新的磁盘约束到达后未再启动 Rust 编译或复制缓存，只复跑已经生成的 Wasm 和浏览器。早先实际 release target 是本工作树下 `target/r78-wasm-budget-receipts/cache`，Native 测试复用已有 `target/fx04-desktop`。没有清理其他任务的缓存。

## 显式备选的实测范围

- 用同一个 R75 staged 构建输入独立执行固定 Binaryen 123 `-Oz --converge`，原优化产物 17,857,736 B、gzip 6,284,993 B，0 个 `env.*` import。Wasm SHA-256 为 `62906c471229f1953d557bebeb1ec66ae3fae96703967b7a30f021c3949c6e9b`，与合流工作树已完成 Web 验收的备用包逐字节相同。这一步只新增收敛迭代，阈值和 gzip 口径相同，不意味着未加 `--converge` 的默认门禁过关。
- 对照这个完全相同的包，合流留有双宽真实 Opacity、眼睛、Blend/Mask、键盘和冷开证据，以及 R73 `820×900 DPR2` 的 17 项相机对照和 170 次实际帧提交。本工作树又用同一包跑完两宽的 Cap Inspector、Alignment、Context 共 6 个配置。新一轮 R75 编辑的直接重复因运行被终止无完成回执，产品功能验证引用的是完全相同 SHA 的合流回执，不混用 A 的源码实验。未在此替代包重测 R73 宽窗/竖幅或 Linux CI。
- 旧静态输出实测再比了 **25 份**。10 份来自收敛优化后 Web 真实 File 下载，15 份来自同源未改的合流 Native 文件管线，分别对之前 R75 原 `.op`、PNG、SVG 逐字节比对。完整文件名与哈希收在 [量测和指纹](measurements.json)。没有去掉可见性、透明度、变量、焦点或导出动作换预算。

正式脚本采用了收敛优化，Linux CI 的耗时和吞吐尚未实测。下方命令保留的是原工作树的量测方法。

## 复跑路径

本地原始包、实验补丁、日志及比对文件放在 `target/r78-wasm-budget-receipts`。下列命令只读取已构建的 release 和资产，不触发 Rust 构建，原 `verify-local-wasm.sh` 仍报告超限。

```sh
common=/private/tmp/openpencil-pen-dev-orca.YLIDTa
out="$PWD/target/r78-wasm-budget-receipts"
b="$common/r33-integrated/optimizer/binaryen-version_123/bin/wasm-opt"
bash "$common/verify-local-wasm.sh" "$out/baseline" be004e5d90aa5ad5f3109af883450c9401919e2a

# Independent packaging experiment, not the CI gate above.
BINARYEN_CORES=2 nice -n 14 "$b" --enable-bulk-memory --enable-bulk-memory-opt \
  --enable-nontrapping-float-to-int -Oz --converge "$out/baseline/pkg/op_host_web_bg.wasm" \
  -o "$out/fallback/optimizer/op_host_web_bg.opt.wasm"
gzip -c "$out/fallback/optimizer/op_host_web_bg.opt.wasm" | wc -c
pkg="$common/r75-integrated/converged/pkg"
cmp "$out/fallback/optimizer/op_host_web_bg.opt.wasm" "$pkg/op_host_web_bg.wasm"
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/fx04-desktop/debug/op-host-web-server"
export OPENPENCIL_R56_DPR=2
node tools/replay-open-cap-product.mjs "$out/fallback/replay-cap" "$pkg" inspector
node tools/replay-open-cap-product.mjs "$out/fallback/replay-alignment" "$pkg" alignment
node tools/replay-open-cap-product.mjs "$out/fallback/replay-context" "$pkg" context
node docs/testing/r69-slides-framing/product-replay.mjs "$pkg" \
  "$out/fallback/replay-r73-narrow" narrow original after --r73
```
