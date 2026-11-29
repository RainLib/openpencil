# R14 串行整稿探索回放

在 Run Settings 的 **Explore multiple variations one by one** 选择 Off，或在首稿之外追加 1–5 稿。前一个方向完成、失败或停止后才开始下一个。R269 起，每个追加方向编辑上一份实际落入画布的结果，失败或停止的候选不成为下一稿的起点。可选 Layout、Style、Creative。未设置单方案模型的槽位用当前主模型。Off 回到已有并行设置，点并行数量或策略也可退出串行。这个选择属于当前聊天页，不写进 `.op`。原 R14 归档包的 2、3、4 表示总稿数，串行只改变启动顺序，不继承上一稿。

当前只支持 native 或 Local／Managed Web daemon 上由操作者配置、已启用的数字环回地址 OpenAI-compatible HTTP 模型，如 `http://127.0.0.1:<port>/v1`。主模型及所有非空方案模型均须可用，不做未授权模型回退。Online、Hosted、CLI、浏览器临时凭据和远端模型保留禁用。服务端独立复核，浏览器的能力标志不能授权。串行保留本地结构检查，不使用额外的模型视觉判定。

队列全部登记后，每次只提交一个方向。单方向 Stop 不移除已落稿或取消其它方向，整体 Stop 同时取消活跃方向并阻止未启动方向。传输停止或超时后等待本地 HTTP 流清理；这不证明外部模型引擎何时释放其内部计算。此前 Build separate versions 是并行整稿，Divide and conquer 是把一个设计拆屏，都不是串行。

公开 Pen R02 证据确认该选项、父子菜单和两次 Esc 顺序。R269 另按 Pen 的公开指南对照了计数和继承语义。OpenPencil 的权限、失败处理与取消未外推为 Pen 账号内的实现。当前专用回放和归档旧基线见 [R269](r269-variation-lineage/README.md)。本页在新版运行时用 Creative 保留 R14 回放中各版本独特标题的断言。

## Web 回放

从仓库根目录运行。需要仓库锁定 Rust 工具链、与锁文件匹配的 `wasm-bindgen`、Python 3、Node.js 和 Chromium。可用 `OPENPENCIL_CHROME_BIN` 指定浏览器路径。

```sh
r14_out="$(mktemp -d)"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit --release
mkdir -p "$r14_out/pkg"
wasm-bindgen --target web --out-dir "$r14_out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r14_out/pkg/assets"
python3 docs/testing/sequential_exploration_replay.py \
  --daemon "$PWD/target/debug/op-host-web-server" --bundle "$r14_out/pkg" \
  --out "$r14_out/browser"
node tools/replay-run-settings.mjs "$r14_out/r4" "$r14_out/pkg"
node tools/replay-editor-menus.mjs "$r14_out/r8" "$r14_out/pkg"
```

R14 主回放不拦截模型目录或伪造 SSE。两个固定应答服务仅监听环回地址，给真实编排提供规划和生成响应。实际 CanvasKit 输入覆盖 Run Settings、两级 Esc、模型搜索 IME、设计提交和 Stop。`providers.json` 记录每次真实请求的开始、结束和最大在途数，`receipts.json` 记录队列事件与保存回执，不写令牌。串行、跳过 B、整体取消均应达到峰值 1，并行 A/B 对照达到 2。最后从独立 daemon 和新浏览器 profile 重开实际保存文件，逐项验证七份落稿的内容，不只比文件名。浏览器回放操作独立样稿副本，不用个人配置、账号或付费模型。CDP 用真实浏览器键鼠和输入事件，不代替原生系统 IME 候选测试。

合流回归故意延后最后两稿的浏览器文档读取，只延后发送，不改 HTTP 内容。实际点 File → Save 时，浏览器提交先前应用的版本，daemon 拒绝旧版本并返回 409。断言两份新稿仍在 live daemon，落盘文件逐字节未改。放行同步后再点击 Save 得到 200，包内保留七份稿。用户看到画布有更新的提示后，可以确认最新画布再保存，或用 Save As 保留尚未同步的浏览器副本。

## Local／Managed route 和 Native

```sh
export OP_VARIANT_MODEL_EVIDENCE_DIR="$r14_out/route"
cargo test --locked --offline -p op-host-services --lib variant_model_tests -- --nocapture
RUST_MIN_STACK=8388608 cargo test --locked --offline \
  -p op-host-services --lib web_chat_team_control::tests
cargo test --locked --offline -p op-host-desktop --bin openpencil-desktop \
  launch_variants::tests -- --nocapture
cargo test --locked --offline -p op-orchestrator --lib variants_run::tests
OPENPENCIL_R4_SKIA_DIR="$r14_out/skia" cargo test --locked --offline \
  -p op-host-native --features gl-host --test run_settings --test editor_menus
```

服务测试直接使用真实 Local／Managed HTTP 路由和独立模型，检查模型、SSE、提交及不受支持的路由。桌面测试启动真实 Rust 宿主并泵送编排事件到画布状态，使用固定环回应答。原生画布用共享 Skia 渲染并派发宿主输入，不打开 macOS 系统窗口。
