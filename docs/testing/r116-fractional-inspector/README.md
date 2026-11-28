# R116 普通 Inspector 的小数 X、Y、W、H

Pen 的匿名临时稿中，`68` 和 `68.000001` 都显示 `68`，但实际折行不同。旧 OpenPencil 连 `67.99` 都会提交成 `6799`。这是显示与文档精度混用，不是 CanvasKit 能不能画到小数像素的问题。

| 真实输入 | Pen 字段显示 | Pen 可见编辑器中的行 | 旧 OpenPencil 提交 |
| --- | --- | --- | --- |
| W `67.99` | `67.99` | `alignme` / `nt` | `6799` |
| W `68` | `68` | `alignme` / `nt` | — |
| W `68.000001` | `68` | `alignmen` / `t` | — |
| W `68.01` | `68.01` | `alignmen` / `t` | — |
| W `68.125` | `68.13` | 未测 | — |
| W `68.123456` | `68.12` | 未测 | — |
| H `42.25` | `42.25` | 不适用 | `4225` |
| X `130.25` | `130.25` | 不适用 | `13025` |
| Y `-12.75` | `-12.75` | 不适用 | `-1275` |

Pen 在未编辑时按 Enter，或者重新输入同一可见标签 `68` 再按 Enter，都保留 `68.000001` 的折行。输入 `73.75` 再按 Escape 不写入。Auto height 的 H 不可编辑，切到 Fixed size 才能实际编辑 H。Pen 使用匿名离线新稿和真实指针、按键、`beforeinput`。可见编辑器逐字 range 的 CSS 宽度从 68 变 69。旧包基线是 `4755667f34806cafc1bea183e8319d6da9488374069fbdf0aedbd4b8fb2ce68e`，跑在独立 daemon，不连接 4310 或 4311 的文档。

实现将这四个输入保存为文档原生 `f64`。面板和未编辑的焦点草稿最多显示两位小数，同一标签不产生历史或把值舍入回文档。R112 的超宽词断行先对文档宽度向上取整，再交给后端塑形。画布真实边框、文件原值及非应急折行路径不向上取整。此处没有承诺更换默认字体，多脚本、输入公式、复杂布局及其它属性的小数规则仍分开验。

## 复跑

```bash
node docs/testing/r116-fractional-inspector/pen.mjs target/pen-alignment-r116/pen
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r116-fractional-inspector/openpencil.mjs \
  target/web-package-review target/pen-alignment-r116/baseline baseline 1298
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r116-fractional-inspector/openpencil.mjs \
  target/web-package-next target/pen-alignment-r116/candidate verify 1298 \
  target/pen-alignment-r116/pen/inter.ttf
bash scripts/cargo-local-verify.sh test --locked --release -p op-editor-ui --lib
```

候选脚本用面板真实控件提交、取消和撤销，用 File → Save 得到 200 后再用冷 daemon 打开磁盘副本。可选字体参数将 Pen 使用的同一份 Inter 仅换入私有浏览器的资源响应，记录实际绘制的字段标签和文本行。不写入构建包或原稿。省略最后一个参数可验证未拦截的正式包的数据路径，实拍标签和字行需带字体参数。

[Pen 参考](pen-observed.json) · [旧包可信输入](baseline-observed.json)
