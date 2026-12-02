# Web release locale startup

In the R185 release-sized bundle, the browser completed the full Simplified
Chinese catalog request before the editor rail appeared, but both rail labels
were English. The Wasm catalog installer validates every runtime label against
the English key set. Three desktop-only document-tab labels were absent from
that key set on Wasm, so the installer rejected the complete catalog. R188
restores the validation keys without enabling desktop document tabs on Web or
weakening validation. An exporter test prevents target filters on future keys.

The optimized bundle built from `bb9cdec1a` measured 6,241,632 gzip bytes, under
the unchanged 6 MiB ceiling by 49,824 bytes. There were no `env.*` imports.
The three fresh Chrome profiles used CanvasKit, 1298 × 900 CSS px, 2× and the
same local fixture. The observer recorded the first published semantic rail
labels. The screenshots show the rendered editor immediately afterward.

| Startup | First rail labels | `zh-CN.json` responses | Components click |
| --- | --- | ---: | --- |
| `?locale=en-US` | Components · Libraries | 0 | Lists Button / Primary |
| `?locale=zh-CN` | 组件 · 组件库 | 1 | Lists Button / Primary |
| Default, no override | 组件 · 组件库 | 1 | Lists Button / Primary |

Both Chinese lanes received the same 143,685-byte, 2,349-key catalog before
their first semantic rail labels. None of the three lanes delivered outbound
requests. The same Wasm also passed 22 inner-shadow authoring checks in each of
the two existing viewport lanes. The running 4331 preview was not changed.

[Chinese startup](zh-CN.png) · [English startup](en-US.png) · [Receipt](receipt.json).

```sh
python3 -m unittest discover -s tools -p 'test_export_i18n_catalogs.py'
python3 tools/export-i18n-catalogs.py --check
node docs/testing/r185-locale-budget/replay.mjs \
  target/pen-alignment-workspace/r188-locale-release \
  target/web-package-build target/debug/op-host-web-server
```
