# R120 从普通画板建立跨页原型

旧 Web 包可以播放已经写好路由的文档，也可以给已有路由配置跨页动作，但普通顶级 Frame 在 Inspector 没有登记为原型目标的入口。对照从同一份两页样稿删去的仅是两张 Frame 的 `screen` 和两个按钮的 `events`，不改画布、矢量、遮罩或 Shader。

1. 在右侧 Context → Motion & Interactions 中点击「设为原型屏幕」。从 B 开始登记，B 得到 `/b`。一次 Undo 删除它，一次 Redo 恢复。再登记第一页的 A，A 仍是入口 `/`。
2. 用两页画布上的现有按钮作为热点。A 的 On tap 跳到 B，设置 800 ms Fade。B 的 On tap 选 Go back。两条动作均由实际 Inspector 编辑，不预置在文件中。
3. 用 Play 在画布里点击 A → B → A，Escape 返回。播放不会写文件或改变已编辑文档。实际 File → Save 返回 200，另起服务和浏览器重开后再次点击同一路线。R119 的 46 页弹层也用这份正式包复验。

只允许有效选区中的可编辑顶级 Frame 登记，已有路径、隐藏或锁定层、嵌套 Frame 和多选不会被覆盖。非入口路径用共享的路径分配规则去重，多语言名称有可用回退。桌面 Play 的自动布线会在整份文档都没有有效显式屏幕时才运行，不会在未登记页上另造入口。Native GL 宿主的属性面板命中和 Undo 已覆盖，不把库测试当作桌面窗口键鼠实拍。

这里解决的是 OpenPencil 的原型制作闭环，不声称是 Pen 同款热点面板。与 Pen 公开入口的区别仍见 [R119 对照](../r119-cross-page-prototype/README.md)。画布可视化连线、管理既有路径和桌面系统操作仍是后续验收范围。

## 正式包与复跑

R118 和 R120 共用同一次正式 Web 构建。初次组合包 gzip 是 6,293,274 字节，比原门禁多 1,818 字节。将原样的 12,557 字节 Logo 从 wasm 中移到已有的静态资源加载路径，桌面仍内嵌，正式包降到 6,278,132 字节，门禁仍为 6,291,456。旧包内嵌 Logo，新包真实浏览器同源请求一次并返回 200，文件哈希与源码一致，Home 上 34×34 CSS 区域的 2× RGB 像素逐一一致。

```sh
export OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server
replay=docs/testing/r120-author-prototype-screens
out=target/pen-alignment-r120
node "$replay/browser.mjs" target/web-package-next "$out/baseline" baseline
node "$replay/browser.mjs" target/web-package-candidate "$out/final" verify
node "$replay/brand.mjs" target/web-package-next "$out/brand-baseline"
node "$replay/brand.mjs" target/web-package-candidate "$out/brand-final" "$out/brand-baseline/brand.json"
node docs/testing/r119-cross-page-prototype/openpencil.mjs target/web-package-candidate "$out/final-overflow" overflow
bash scripts/cargo-local-verify.sh test --locked --release --no-run --lib \
  -p op-editor-core -p op-editor-ui -p op-host-native -p op-host-web -p op-orchestrator -p op-preview-core -p op-i18n \
  --features op-host-native/gl-host,op-host-web/canvaskit,op-preview-core/gl-host \
  --message-format=json >"$out/native-build.jsonl"
node "$replay/run-rust-gates.mjs" "$out/native-build.jsonl"
```

原稿、预览中的文件、正在运行的包都不被这些复跑改写。查看 [跨页制作回执](evidence.json) 和 [同包的模型菜单回执](../r118-model-picker/candidate-evidence.json)。
