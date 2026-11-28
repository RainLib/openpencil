# R119 跨页原型编辑验收

修复了已有路由画板不能从其他文档页选中的问题。旧版 Play 能执行预先写入的跨页跳转，但在 A 上新建点击动作时，Inspector 只提供 A 的 `/`，无法选 B 的 `/b`。

| 实测 | 结果 |
| --- | --- |
| 公开 Pen Web，匿名、断网草稿，1298 × 1029，DPR 2 | 选中 Frame 后检查 Inspector，并在命令面板搜索六个关键词。`prototype`、`hotspot`、`interaction` 无结果，`link` 只匹配解除组件关联，`slide` 和 `page` 有 Slides 与 Present browser。没有观察到可对照的通用热点编辑入口。 |
| 旧 Web 包，预置动作 | 在原型内实点两侧按钮可走完 A → B → A。 |
| 旧 Web 包，同份稿去掉 A 按钮的动作 | 从 Inspector 新建 On tap 默认回到自身，菜单没有 B。 |
| 新 Web 包，同份去掉动作的稿 | 新建 On tap 默认到 B。可显式改为 A 再选 B，一次 Undo 回 A，一次 Redo 回 B。用实际面板配置 800 ms Fade，Play 内点击两次经 B 回 A。退出不改文档、不写文件。File → Save 返回 200，冷启动新进程和 Chromium 后，仍能再走一遍 A → B → A。 |
| 新 Web 包，1120 × 760，DPR 2，46 页 | 滚轮从弹层顶部滚到末项 `/b` 并选中。Inspector 本身没有滚动，关闭再开从顶部显示。 |

公开 [.pen 文件格式](https://docs.pen.dev/for-developers/the-pen-format) 描述多页文档，[Presentations](https://docs.pen.dev/core-concepts/presentations) 描述画板放映。这两种都不能当作设计图层热点的证据。匿名参考覆盖的是当时的公开 Web 入口，不推断登录后或 Pen 桌面端的功能。原型两张画板带 SVG 和 Shader，本轮实际 Web 走完整路线，800 ms 的共用时钟及 Reduce Motion 由独立的 Rust 测试覆盖，并未重新逐帧比较 Pen。

## 改动范围

导航目标取文档内所有已标注的顶级 Frame，按路径去重、当前页优先，并排除 Play 不接受的标记。显示／隐藏图层和 Motion 的选择范围还是当前画板。短菜单保持原有排布，长菜单限制在 Inspector 可见区内，绘制、滚动和鼠标命中共用同一几何。

原型目标画板在本轮样稿里已经标记为 Screen。从裸画板建立 Screen 路由没有纳入这个验收，不能把它或桌面系统键鼠验收算成已通过。

## 复跑

脚本用临时浏览器和文档副本。Inspector 只读取真实 CanvasKit 文字绘制位置作指针落点，编辑、播放、保存全部通过真实输入。冷开和旧版预置路线对照不拦截 CanvasKit。打开 Play 前等待浏览器收到文档，点击前验证舞台颜色和入口动效结束，避免误点尚未交互的入场帧。

```sh
export OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server
replay=docs/testing/r119-cross-page-prototype
evidence=target/pen-alignment-r119
node "$replay/pen.mjs" "$evidence/reference"
node "$replay/openpencil.mjs" target/web-package-latest "$evidence/baseline" baseline
node "$replay/openpencil.mjs" target/web-package-latest "$evidence/control" control
node "$replay/openpencil.mjs" target/web-package-next "$evidence/candidate" verify
node "$replay/openpencil.mjs" target/web-package-next "$evidence/overflow" overflow
bash scripts/cargo-local-verify.sh test --locked --release -p op-editor-core -p op-editor-ui -p op-preview-core interaction
bash scripts/cargo-local-verify.sh test --locked --release -p op-preview-core routed_shader_clock
```

[机器回执](evidence.json) 保留两个包的哈希、候选包的配置信息和实测结果。截图与可编辑的保存样稿写到上述 `target/pen-alignment-r119`，原始样稿和已运行的预览不被改写。Rust 复用工作区 `target`，候选暂存仍用固定包名。候选 Web 包 gzip 6,276,736 bytes，低于 6 MiB，宿主环境导入为 0，15 套语言键完整。54 项 Rust 测试通过。
