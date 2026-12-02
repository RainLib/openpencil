# Keeping the real Shader range inside the Web Wasm budget

The integration of the Tube sample and the real numeric gesture initially
measured 6,294,411 optimized gzip bytes. The existing ceiling is 6,291,456.
Nothing about the limit, Rust release flags or Wasm optimizer changed.

The Web-only English fallback now holds 16 key/value pairs per index record.
Binary search reads the leading key of each block, followed by a bounded
scan for the exact key. Keys and values remain immutable, separate UTF-8
pools. Even a missing key needs no heap allocation, parsing or network
request. The same source entries and the desktop lookup remain unchanged.

| Full converged Web package | Wasm gzip bytes | Margin |
| --- | ---: | ---: |
| R205 Tube alone | 6,290,388 | 1,068 |
| R205 + R203, old English pack | 6,294,411 | −2,955 |
| R205 + R203, block-indexed English pack | 6,289,046 | 2,410 |

The production gate also verified zero `env.*` imports. Native English
parity compares all 2,373 exact keys and values against the canonical
literals, including order, defaults and misses. The exporter verifies
the same key set for all 15 languages.

The production Chrome replay opened the actual Components tab in all
three lanes, including the named fixture component. English delivered
no locale request. Explicit and default Chinese each loaded one catalog
before drawing the first named rail. No external HTTP request was
delivered. [Browser receipt](web-english-locale-receipt.json)
