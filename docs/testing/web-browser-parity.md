# WEB-01 · Live Browser 对比评估

2026-11-28，OpenPencil 基线 `884e797e5`，Jian `1963ccb80995acc2a9de7b2810e57a8b54ef29cc`。本轮只做评估和独立样本，没有修改产品代码、Jian 引用或现有 Pen 文档，没有部署或创建对外分享。

R9 后续在同一站点样本验证了 Web Design 的隔离嵌入。用法、当前降级和独立 Chrome 回放见 [Web Browser slot replay](web-live-browser-slot.md)。下文保留 WEB-01 基线记录。

**建议先做桌面画布内的 Browser 图层和「固化为可编辑快照」。** OpenPencil 已有实测可保存重开的 DOM 快照，也已有运行手写 `.op` 原型的能力。缺的是让原站的 JavaScript、表单、导航在画布里的浏览器实例继续运行，再从同一个实例分出静态设计层。独立浏览器侧栏、外部打开和 HTML 原型导出都不能补上这一缺口。

## 公开入口和实际证据

| 场景 | Pen | OpenPencil Rust |
| --- | --- | --- |
| 独立浏览器侧栏 | **文档** 桌面顶栏地球图标打开内置侧栏，可输入 localhost，可选择元素后 Import。侧栏本身不是画布节点。[导入文档](https://docs.pen.dev/core-concepts/import-and-export#web-pages-desktop-app) | **源码** 原型的 `open_url` 是交给系统浏览器或新标签页，没有同类通用浏览器侧栏。 |
| 交互 Browser 图层 | **文档** 桌面 Browser 工具在画布放置网址，点击激活页面，属性可改 URL、设备和 Zoom。更新日志明确提及画布浏览器链接、滚动位置和表单恢复，但本机未确认其跨文件或跨会话保存规则。[图层文档](https://docs.pen.dev/core-concepts/import-and-export#live-browser-layers-desktop-app) · [更新日志](https://www.pen.dev/changelog) | **源码与测试** 当前 `.op` 无 Browser 节点。导入 `.pen` 的 `browser` 会诊断并降为 Frame，不保留可运行 URL。 |
| 可编辑网页快照 | **公开操作** 实际打开 Web 的 Website URL / Import 入口，未提交网址。**文档** Web URL 导入由服务端取公开页面，Chrome 扩展可取当前页或选区并导入桌面或 Web。桌面 Browser 图层可从属性进入侧栏，再用 Reproduce on canvas 生成可编辑层，Screenshot 则生成图像。导入层不保留原网页交互。[实见入口](https://app.pen.dev/import) · [导入文档](https://docs.pen.dev/core-concepts/import-and-export) · [处理位置说明](https://www.pen.dev/privacy-policy) | **实测** 对浏览器里的已交互页面运行仓库 DOM 提取器，再由 `op import:snapshot` 生成 `.op`。在 Web 编辑器改标题、保存、重开成功。Play 下点击、输入、打开回执均不作用于原站。桌面原生二进制离屏可渲染该 `.op`，未跑桌面窗口保存。未安装扩展，仅验证其共用的提取器和导入器。 |
| 本地演示和原型 | **文档** 选中 Browser 图层，`Cmd/Ctrl+P` 找 Present browser，演示里有地址栏、前进、后退、刷新，`Esc` 回画布。另有 Slides / `Cmd/Ctrl+Enter` 和 PDF，不能据此推断设计层热点和路由的支持范围。[演示文档](https://docs.pen.dev/core-concepts/presentations) | **实测** 另写的 `.op` 在 CanvasKit Web 编辑器 Play 中可点击、输入并 A→B→返回。它运行 `.op` 中写的事件和状态，不包含原网页。 |
| 分享与导出 | **文档** 桌面登录后 Share 上传一个可更新的只读设计快照。未发现公开说明保证读者能在链接里运行 Browser 图层，未验账号内发布。HTML 导出是设计代码，不能当作原站发布。[分享文档](https://docs.pen.dev/core-concepts/sharing) · [导出文档](https://docs.pen.dev/core-concepts/import-and-export#design-to-code) | **实测** 本地独立 HTML 原型能点击、前进和返回，但默认 `bind:value` 不回写应用状态。HTML deck 只能放映静态板。**源码与测试** 桌面 Share 输出带板式查看器和可下载 `.op` 的本地 HTML，与原型代码生成是不同出口。未实测桌面 Share 窗口或托管链接。 |

Pen Desktop 已运行，但该次仅以临时样本为目标的 `browser` 工具请求返回 `-32603` 和 plan usage limit，随后停止 Pen 工具操作。桌面图形会话锁定，未走窗口操作，也没有改用其他账号、请求或已打开的设计原稿。故侧栏、画布内表单、Present Browser、固化、保存重开是待桌面验证项目，不等同于产品不支持。公开 `.pen` 2.26 schema 能证明 Browser 有地址、设备、Zoom、滚动位置和尺寸等配置字段，不能证明账号、表单、Cookie 或导航历史如何落盘。[桌面工具的官方可用性](https://docs.pen.dev/getting-started/ai-integration#mcp-tools) · [公开格式](https://docs.pen.dev/for-developers/the-pen-format)

## 同一 URL 的可复跑样本

在仓库根目录运行，样本不需要网络依赖、账号或真实用户数据。

```sh
python3 -m http.server 8741 --bind 127.0.0.1 \
  --directory docs/testing/fixtures/web-browser-parity
```

1. 打开 `http://127.0.0.1:8741/index.html`。点 **Count click**，应从 `Clicks 0` 变为 `Clicks 1`。在 **Test label** 键入 `WEB01-42`，应出现 `Draft label: WEB01-42`。
2. 点 **Open receipt**，核对 URL `/receipt.html?label=WEB01-42&taps=1` 和页面 `Received label: WEB01-42`、`Received clicks: 1`。点 **Back to interaction desk**，应回到 `index.html`，样本重新初始化。本次三项浏览器操作均实测。
3. 要核对 Pen Desktop，先在自己的空白临时文档从地球图标打开该 URL，再创建画布 Browser 图层加载同一 URL。在图层内独立执行步骤 1–2，检查进入演示时能否继续操作，退出后选区是否恢复。回起始页再次输入后固化，检查生成的是独立可编辑标题与容器，保存重开后仍能逐层选择、改字和移动。图层内输入、导航与冻结要在目标里完成，系统浏览器完成不能算通过。Pen Web 公开 URL 导入由远端服务器取页面，不能拿本机 loopback 比较，扩展是单独的浏览器端导入路径。

### OpenPencil 的快照与保存

在源页面完成步骤 1 但不提交。在 Chrome Capture 可选 `#capture-card` 后下载 JSON。也可直接在样本页控制台设置 `globalThis.openpencilSnapshotOptions = {root: document.querySelector('#capture-card')}`，运行仓库的 [snapshot-extractor.js](../../crates/op-html/assets/snapshot-extractor.js)，取其下载的 `snapshot.json`，然后删除该选项。实测使用相同的提取逻辑，只把下载输出改成测试读取返回值，没有安装扩展或写剪贴板。

```sh
cargo build --locked -p op-cli -p op-host-desktop
op_web01_dir=$(mktemp -d)
```

把下载的 `snapshot.json` 放入 `op_web01_dir`，然后在同一个终端运行下列命令。Web 运行时初次构建需要仓库的 wasm 工具链。

```sh
target/debug/op import:snapshot "$op_web01_dir/snapshot.json" --out "$op_web01_dir/filled.op"
target/debug/openpencil-desktop --render-shots \
  "$op_web01_dir/filled.op" "$op_web01_dir/native" 1 --full-content
OPENPENCIL_SERVE_PORT=8744 bash scripts/start-web-rust.sh "$op_web01_dir/filled.op"
```

在 `http://127.0.0.1:8744/` 打开图层面板，`Interaction desk` 是标题文本节点，不是整页图片。本次通过编辑器的本地 MCP `op --port 8744 update <标题节点 ID> '{"content":"Interaction desk (edited)"}'` 改字，再点 Web 文件菜单的保存。`filled.op` 落盘且重载后仍呈现新标题。Play 中再次试计数、输入和回执，画面仍是 `Clicks 1`，没有新导航，证明静态快照未复制 JS 或输入组件功能。表单框被导入为形状，本次输入内容只因页面将它渲染到了旁边的状态文字才被捕获。回执页可用同法单独捕获。

实测填写页为 20 个节点（12 Frame、8 Text），回执 10 个，均无导入警告。直接对 `index.html` 跑 `op import:html`，导入的是源初始文本 `Clicks 0` 和 `Draft label: empty`，另有一条 input 类型降级提示。它和捕获已运行 DOM 是两条路径。

### OpenPencil 的原型、文件导出与发布边界

另开 [手写 `.op` 样本](fixtures/web-browser-parity/authored-prototype.op) 的临时副本。两个场景是用 `.op` 的事件、路由及状态重做的，不是从站点导入的。启动新的编辑器实例，进 Play，按同样的点击、填写、打开回执和返回顺序。实测回执收到 `WEB01-42` 与 `1`，返回后它们仍在会话中，Play 未改写磁盘文件。可另在桌面窗口打开同一副本复测。

```sh
cp docs/testing/fixtures/web-browser-parity/authored-prototype.op "$op_web01_dir/prototype.op"
OPENPENCIL_SERVE_PORT=8742 bash scripts/start-web-rust.sh "$op_web01_dir/prototype.op"
```

在另一个终端令 `op_web01_dir` 指向同一个临时目录，从初始 Interaction desk 页面导出并仅在本机浏览器打开，未部署。

```sh
target/debug/op --port 8742 codegen:export --framework html \
  --nodes start,receipt --out "$op_web01_dir/published"
target/debug/op --port 8742 export-deck --format html \
  --output "$op_web01_dir/published/deck.html"
python3 -m http.server 8743 --bind 127.0.0.1 --directory "$op_web01_dir/published"
```

- `component.html` 含 OP 生成的交互代码，无 iframe。WEB-01 基线的 `Count click` 和 A→B→返回正常，原生输入框能键入 `WEB01-42`，但 B 的 `Received label:` 为空、计数为 1。基线只读取 `bind:value`，原生 `input` 事件只派发已有的 `onChange`。临时给 `test-field` 加显式 `onChange` 能回写，这一旧行为仍受支持。
- FLOW-01 修复了独立 HTML 对 `$app.<key>` / `$state.<key>` 的 text input、textarea 和 number input 回写。同一原样稿未添加显式处理，实测编辑后回执、返回均保留输入值。存在显式 `onChange` 时先写入绑定值，再执行原回调一次。浏览器复测脚本在 `tools/check-html-value-bindings.mjs`，可比较基线、修复版及 `crates/op-codegen/fixtures/html_value_bindings.op` 的独立 HTML。
- `deck.html` 为当前页面的一张放映板。实测有静态文字和图形，没有可输入的表单或原型路由。桌面 Share 从整个文档组装查看器和 `.op` 文件，不等于这个单页 deck，也不等于 `component.html`。其九项本地合同测试通过，桌面发布界面未验证。

## 实现范围和接入点

| 优先级 | 最小范围与验收 | 接入点 |
| --- | --- | --- |
| P0 桌面 | 先支持一块可摆放、缩放、重开的 Browser 图层和本地 Present，发布仅承诺静态回退。本机样本必须在图层内完成点击、键盘/IME、输入、表单提交和站内回退，进入和退出 Present 不丢当前测试会话或画布焦点。浏览器视图独立于 Skia 和 `.op` 原型路由，保留 Design 选择和浏览焦点的明确切换。初版可只支持顶层矩形图层与普通画布缩放/平移，复杂遮罩/旋转和多个同时活动视图后置。 | [Jian 节点 schema](../../vendor/jian/crates/jian-ops-schema/src/node/mod.rs) 与 [场景投影](../../vendor/jian/crates/jian-scene/src/layout_scene.rs) 管稳定配置和占位。[Pen 兼容层](../../crates/op-pen-loader/src/payload/pen_dev_structure.rs) 支持后再从告警 Frame 映射到新节点。`op-host-native` / `op-host-desktop` 挂载隔离的宿主浏览视图和本地呈现。[现有 `OpenUrl` 分发](../../crates/op-preview-core/src/effect_delivery.rs) 仍只做外链。 |
| P0 可编辑固化 | 从图层当前已运行的 DOM 做一次明确的「固化为可编辑快照」。把可识别文本、框和媒体作为同页独立兄弟层插入，单次撤销可移除。保存、重开后可编辑，不改原 Browser 的 URL 或运行态。仅持久化节点配置与用户明确选择的快照，不把 Cookie、历史、表单凭据或任意网页脚本写入设计。遇到不可读取的内容应报告限制，单列「截图」动作。 | [现有提取器](../../crates/op-html/assets/snapshot-extractor.js)、[快照导入](../../crates/op-html/src/snapshot.rs)、[MCP 导入](../../crates/op-mcp/src/import_snapshot_tool.rs)、[本地摄取](../../crates/op-host-services/src/mcp_live/snapshot_ingest.rs)。服务端 [URL HTML 导入](../../crates/op-host-services/src/import_html_url.rs) 是受来源筛选的源 HTML 路径，不用于实现实时会话或绕过限制。 |
| P1 Web 实验 | 只测试目标明确允许嵌入的页面，先做 iframe 定位、失焦和报错 UI。不承诺任意站点，更不假定跨源 iframe 可读取 DOM。编辑固化可复用有权限的扩展，或使用站点明确合作的接口。被站点拒绝时展示静态快照和标记清楚的外链，不代理绕过。 | [Web 视频覆盖层](../../crates/op-host-web/src/video_overlay.rs) 和 [预览位置计算](../../crates/op-host-web/src/widget_host/preview_video.rs) 可参考几何与挂载生命周期，不提供 iframe 的输入、堆叠或权限能力。[CSP `frame-ancestors`](https://www.w3.org/TR/CSP/#directive-frame-ancestors) · [HTML 跨源对象规则](https://html.spec.whatwg.org/multipage/browsers.html#cross-origin-objects) |
| P2 发布 | 先用带明确来源标识的快照或占位交付，外链不可标成 Live Browser。本机 `127.0.0.1` 不是收件人可访问的演示。另评估共享查看器允许哪些远程嵌入及其降级，再单独承诺线上交互，不以桌面 Present 或 HTML deck 代替发布测试。FLOW-01 单独修复了 HTML 原型文本输入回写，不代表实现了 Browser 图层。 | [桌面分享出口](../../crates/op-host-services/src/export_share.rs)、[Deck 输出](../../crates/op-host-services/src/export_html.rs) 与 [独立 HTML 原型编译](../../crates/op-codegen/src/codegen_html_prototype.rs) / [运行时](../../crates/op-codegen/src/codegen_html_prototype.js)。 |

除了上述浏览器操作、文件落盘和离屏渲染，还复跑了现有 Rust 回归。首项通过 1 个测试，验证 `.pen` Browser 兼容降级与保留邻层，第二项通过 9 个测试，验证桌面 Share 的文件合同。它们不替代桌面交互实测。

```sh
cargo test --locked -p op-pen-loader unsupported_layers_are_diagnosed_at_source_indices_without_losing_neighbors
cargo test --locked -p op-host-services --lib export_share::tests
```
