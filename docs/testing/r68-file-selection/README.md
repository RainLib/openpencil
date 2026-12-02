# R68 · 文件绑定 Web 的选区镜像

基线为整合提交 `44a4d39a0`。问题不在 Slides 选中的画板，也不在 PDF 或 Play。R66 已经正确选中 C。普通文档上传或 Save 在 daemon 替换快照时顺带重置了选区，而浏览器的选区键仍是 C，没有理由再次发送。因此浏览器还选 C，但外部 REST/MCP 读不到它。

## 实际顺序

深色 1298 × 1029、820 × 900 CSS px，均为 DPR 2。两组都由隔离 Chrome 驱动实际 CanvasKit，daemon 只绑定 [A/C/B 合成稿](../r48-deck-fallback/east.op) 的一次性 loopback 副本。在同一轮同时读 Web 可访问行、真实 Inspector 输入、daemon 文档版本、REST 选区和实际 MCP `get_selection`。输入与网络原始时间戳在回执里。以下两个尺寸都得到同样的版本顺序和节点 ID。

| 实际操作 | daemon 内容版本 / 顺序 | 浏览器选区 | 原 daemon REST / MCP | 修后 daemon REST / MCP |
|---|---|---|---|---|
| 打开草稿，无操作 | 1，A/C/B | 无 | 无 | 无 |
| 点击 C，拖动 A 还未抬手 | 1，A/C/B | C | `r48-c` | `r48-c` |
| 在 C 下方放开 A，周期上传确认 | 2，C/A/B | C | 无 | `r48-c` |
| Undo → Redo | 3，A/C/B → 4，C/A/B | C | 无 | `r48-c` |
| File → Save，明确确认前镜像为 C | 5，C/A/B 写入文件 | C | 无 | `r48-c` |
| Save 后一次 Undo | 6，内存 A/C/B，磁盘仍是 C/A/B | C | 无 | `r48-c` |
| Esc，随后重新选中 C 并删除 | 6（Esc 不发内容）→ 7，A/B | 无 | 无 | 无 |
| Undo 删除 | 8，A/C/B | 历史恢复真实 C | 无 | `r48-c`，且 MCP 返回 C 节点 |

按住拖动不提交。抬手后先读到浏览器行顺序 C/A/B，但 daemon 仍是版本 1 的 A/C/B。随后的真实 `POST /api/mcp/document` 带现有 `baseVersion` 递增版本，不写原文件。修后无需再发一次 C 的选区消息来弥补清空。Save 是另外一个同文件的快照安装点。实测 `/api/file/save` 返回 200，文件字节已写入，紧接着一次 Undo 还原完整文档，没有多出历史步骤。新 daemon 和新浏览器从真正写出的字节重开，显示 C/A/B，无继承选区。画板内容和原可用画布不变。

## 改在同文件的安装点

浏览器只在实际从 daemon 收到带文件绑定的快照后，记录临时的宿主文档 epoch 和 editor generation。周期上传及 Save 只有仍是这个文档时才附加传输标记 `fileBoundEdit`。该标记不携带选区值、不落盘，也不改变 `{selectedIds, activePageId}` 协议。

daemon 通过原版本校验后，在同一状态锁里保留**当前 daemon 已收到**的选区。安装完成后，只有仍在同一可用页、且可解析为实际节点的 ID 才留下。选择顺序不跟着叠放顺序变，原 anchor 若已删除则回落到最后一个有效选择。未标记的全量替换、未绑定文件、在线和活跃协作不走新分支。没有改变浏览器历史和相机、R66 鼠标语义、R54 取景、画布渲染或笔触。

## 负控

- **用户清空和删除。** Esc 通过原选区请求发出空选择、版本不变，Inspector 退出，选区 PDF 禁用。Backspace 删掉真正选中的 C，浏览器行和 MCP 实际节点均消失。之后 Undo 由既有历史恢复 C，而不是由同步猜测选区。
- **外部协议反馈。** 另一 loopback 客户端 REST 明确清空镜像，浏览器 C 按原单向协议仍保留。即使再拖排并发布内容，daemon 也不重新猜出 C。另用真正的 MCP `clear_selection` 触发既有版本反馈，双宽均观察到浏览器清除 Inspector/选区，没有浏览器回写内容或版本震荡。
- **真正换稿。** 通过 File → Open 实际选择第二个合成稿，刻意重用页面及节点 ID，仅给 C 改名和换坐标。浏览器和 daemon 都不继承 C，普通替换不带标记，原文件不会被第二个稿覆盖。服务测试另覆盖未标记的版本化替换、过期版本冲突、真实页切换和多选内删除 anchor。
- **真实输出。** 两个视口都在拖排/Undo/Redo 后从 Slides 界面导出，发送 `boards:["r48-c"]`，HTTP 200 下载为 C 单页 500 × 260。Present 画出真正的 C，Esc 回 C 和原画布。基线也能正确 PDF/Play，进一步证明丢的是 daemon 镜像，不是宿主选区。

## 回执与复跑

| 证据 | 1298 × 1029 | 820 × 900 |
|---|---|---|
| 基线浏览器、请求顺序、服务原始回执 | [宽](evidence/before-wide.json.gz) | [窄](evidence/before-narrow.json.gz) |
| 修后同一完整回执 | [宽](evidence/after-wide.json.gz) | [窄](evidence/after-narrow.json.gz) |
| 修前 / 修后拖排截图 | [前](evidence/before-wide-drag.png) / [后](evidence/after-wide-drag.png) | [前](evidence/before-narrow-drag.png) / [后](evidence/after-narrow-drag.png) |
| 修后选区 PDF / 实际放映 | [PDF](evidence/after-wide-selected.pdf) / [图](evidence/after-wide-present.png) | [PDF](evidence/after-narrow-selected.pdf) / [图](evidence/after-narrow-present.png) |
| 修后实际文件 / 新宿主读回 | [OP](evidence/after-wide-saved.op) / [JSON](evidence/after-wide-reopened.json) | [OP](evidence/after-narrow-saved.op) / [JSON](evidence/after-narrow-reopened.json) |

每个视口保存的前后文件逐字节相同，放映稳定帧的 C 颜色包络也相同。[状态摘要](evidence/summary.json)

原 R66 双宽点击、焦点、拖排和长列表回放通过。R54 原空画布回归双宽仍放映 B，回到 C 边缘，缩放维持 73% / 40%，B 能编辑并 Undo。Rust 通过 325 项服务测试、24 项 Web 同步测试与 3 项 Save 契约测试。[R66 宽](evidence/r66-wide.json.gz) · [R66 窄](evidence/r66-narrow.json.gz) · [R54 宽](evidence/r54-wide.json.gz) · [R54 窄](evidence/r54-narrow.json.gz)

复用现有本地 Cargo target、daemon 和字体包即可。所有端口和文件都属独立短时 fixture。读原始回执用 `gzip -dc`。[构建哈希](evidence/build-hashes.json)

```sh
run="$(mktemp -d /tmp/op-r68.XXXXXX)"
r68=docs/testing/r68-file-selection
r60=docs/testing/r60-slides-rail
cargo build --locked --offline -p op-host-web-server
CARGO_TARGET_DIR=target/r1-wasm cargo build --locked --offline --release \
  --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
wasm=target/r1-wasm/wasm32-unknown-unknown/release/op_host_web.wasm
mkdir -p "$run/pkg"
wasm-bindgen --target web --out-dir "$run/pkg" "$wasm"
bash tools/stage-web-assets.sh "$run/pkg/assets"
node "$r68/replay.mjs" "$run/pkg" "$run/after"
node docs/testing/r66-slides-selection/replay.mjs "$run/pkg" "$run/r66"
bash "$r60/stage.sh" "$run/diagnostic" "$wasm" "$run/pkg/assets"
node "$r60/compat.mjs" "$run/diagnostic" "$run/compat" r54
cargo test --locked --offline -p op-host-services --lib web_canvas_server
cargo test --locked --offline -p op-host-web --features canvaskit --lib live_sync
cargo test --locked --offline -p op-host-web --features canvaskit --test save_payload_contract
bash tools/check-file-line-cap.sh
```

基线用 `44a4d39a0` 独立生成的 server 和 pkg，运行 `OPENPENCIL_REPLAY_DAEMON=/path/to/base-server node "$r68/replay.mjs" /path/to/base/pkg "$run/before" before`。只合成文件，不使用在线账号或真实项目。真实浏览器范围是文件绑定的 managed loopback，服务单测也覆盖 Local。没有将这些结果外推至在线协作、VS Code 快照、未绑定文档的连续 Open 或桌面系统窗口。
