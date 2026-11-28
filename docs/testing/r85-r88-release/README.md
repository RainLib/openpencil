# R85–R88 · 预览合流回执

原有 4310 服务和样稿不变，新包通过合流验收后，换到了同一个 Web 预览目录。浏览器重新打开实际渲染出 2596 × 2058 的画布和可操作控件。这里的对齐是下面逐项通过的范围。未宣称整个产品 1:1。

| 切片 | 同一正式包的结果 | 还没覆盖的范围 |
| --- | --- | --- |
| 数字 Scale | 宽窄两组各过 7 种真实输入。宽高、倍率和九点锚几何与参考一致。保留鼠标菜单回焦和 K 的选中倍率，预设在 2.5x 之后选 2x 得到原始的 2x。另一次 Web 回放通过原始 R82 手柄、预览取消、一次撤销及保存重开。 | 多选、旋转、约束布局、实例和复杂效果的完整变换，以及顶部图标、焦点蓝色细节。 [参考、截图及逐案数据](../r85-scale-panel/README.md) |
| 浅色工具轨 | 双宽光学位置和抽样色通过，暗色 14 个区域保持不变。窄窗 Frame 遮罩差从 2.49 降到 0 CSS px²，Move 从 28.81 降到 0.33。 | Hand 等仍有遮罩差，未包含画布浅色背景和菜单外阴影。 [差异量化](evidence/light-rail.json) |
| Play 变倍中换板 | 两宽的 Fit 与 100% 均从新板首帧到达目标，旧版本有 4–11 个中间帧，现在为 0。低动效两宽、退出保留编辑态，以及 Native Skia 的 R32 首帧用例通过。 | 未把普通变倍曲线认定为逐帧一致。 [首帧数据](evidence/presentation.json) |
| 最新 Agent Team | 从旧消息跳回最新 roster，指针和键盘均可。展开的成员带真实模型和会话回执。在 A 未释放时接受 B 的 Stop，B 没调用模型，轮到时返回 Stopped，A 和 C 确实进稿。Native Skia／AccessKit 的回焦及成员记录用例通过。 | 回放连接本地受控 provider，不代表另一个产品的登录团队、Hosted 或 Online。 [请求与终态](evidence/team.json) |

R15 是单独的稿内动画。三次 Shader／SVG／蒙版实际 A→B→A，独立 B 的首帧为 812.6–814.5 ms，退出后均零提交。没有把缩放界面动画当成稿内转场通过。 [同包指纹与回执](evidence/verification.json)

正式包以 `87f5d9a0b` 构建，SHA-256 为 `11801aa5b55b491cb3759dbb1c8c850e49f31d8e03853de439bb3f5674ee7c3a`。Gzip 6,285,588 B，低于既有 6 MiB 上限 5,868 B，无 env 导入。15 套语言目录各 2293 键。根工作树使用同一固定 `target`，已清掉临时替换包，只保留当前的 `target/web-package/op_host_web_bg.wasm`。随后拆分源码模块的 `f90d251c0` 只重组代码和同一动作的宿主接线，Desktop、Native 与 Web 类型检查通过。

原生与共用 Rust 的复验以 `f90d251c0` 一次固定目录构建。内核 Scale 4 项、Play 9 项，共用工具轨 3 项、属性栏 276 项，Native Scale 相关 8 项、Play 与 Team 各 1 项通过。这里的 AccessKit 是宿主的树及焦点验证，未测试 macOS 系统读屏全流程。 [测试组记录](evidence/verification.json)
