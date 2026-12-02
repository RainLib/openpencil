# R121 从提示词得到可编辑的 SVG

R118 已把 SVG 分区放进与 Pen 匿名 Web 相同位置的模型选择器，但没有可调用的供应商。R121 在本机 Web 和桌面接入 QuiverAI Arrow 2。配置后，悬停 SVG 行能展开子菜单，并保留模型搜索焦点。用户须另点「生成 SVG」才送出当前草稿，不会同时发起普通聊天，也不发送文档、图层或附件。

服务端按 [QuiverAI 公开接口](https://docs.quiver.ai/api-reference/create-svgs/generate-svg) 发送一次请求，仅接收内联 SVG。返回结果走共享导入器，进入原页面的普通图层组，可改选中图层、撤销或重做。请求期间拒绝重复触发，文件已更换或目的页已删除时不写入。旧版、未配置和共享在线 Web 都保留禁用入口。

## 可对照的确认结果

- 第一次正式浏览器回放发现两处实际差异。键盘的镜像按钮能关闭弹层，却跳过了普通按键的任务派发。SVG 按源文件顺序存进 OpenPencil 的从上到下图层表，也让后画的波浪完全被前一层遮住。
- 将任务派发移入统一帧回调，鼠标、键盘和辅助功能通路都能启动同一请求。普通 SVG 导入与生成共用的导入器按 SVG 画序转换根和嵌套层级。1298×1029、DPR 2 下，三种样本颜色从只见两层变为红色 2,740、浅蓝 3,045、深蓝 2,165 个抽样像素。
- Web 使用独立 Chrome 和临时 `.op`，在接口边界返回固定样本。验证悬停不夺走搜索焦点、忙时不重复生成、鼠标和键盘送出同一未改草稿、HTTP 502 后可以再次操作且文档没变、一次 Undo／Redo 保留图层 ID。还实际拖动生成的圆形 16 × 12 CSS px，确认是可编辑图层，再撤销以保留分组示例。File → Save 返回 200 并冷进程重开，未配置入口保持禁用。
- 桌面与 Web 共用原页面投递、向量转换和单笔历史。桌面有独立后台完成回归，不把测试通道当成实际 macOS 窗口键鼠实拍。

本轮没有使用真实 QuiverAI 账户。Pen 匿名 Web 公开的四个模型项仍有差距。R121 只接入 QuiverAI，不显示假的 Pen Core／Pro 或 Recraft 选项。包含渐变、变换、蒙版和动画的 SVG 完整保真、供应商设置界面与在线账号路线继续对照。

## 试用与复跑

已有 QuiverAI 配置时，将 `OPENPENCIL_QUIVER_API_KEY` 提供给桌面或本机 daemon 的启动进程。Web 只在单用户 `Local` 模式且实际监听环回地址时启用，不在 Managed、Online 或对外监听的 daemon 开放。浏览器只收到能力布尔值，密钥不进入浏览器设置或设计文件。

```sh
export OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server
node docs/testing/r121-editable-svg/browser.mjs target/web-package-build target/pen-alignment-r121/browser
bash scripts/cargo-local-verify.sh test --locked --lib \
  -p op-editor-core -p op-editor-ui -p op-host-services -p op-host-web \
  --features op-host-web/web,op-host-web/canvaskit svg
bash scripts/cargo-local-verify.sh test --locked --release \
  -p op-host-desktop --bin openpencil-desktop quiver_svg
```

查看 [正式包回执](evidence.json) 与 [R118 的 Pen 模型菜单原始对照](../r118-model-picker/README.md)。相关 Rust 用例 118 项均通过。Rust 和 Wasm 继续复用同一个 Cargo `target`，浏览器验收用固定 `target/web-package-build`。正式包为 6,283,402 gzip 字节，低于原有 6,291,456 字节门禁。4310–4314 原预览包未被替换。
