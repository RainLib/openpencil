# R260 · Editable static SVG paint

The [exact R258 fixture](../r258-svg-complex/complex-paint.svg) has a Pen
reference with orange CSS paint and stationary source animations. The new
regression checks the imported, serialized and reopened `css-color` path
for fill `#dd651f`, stroke `#6419e6` and width 4. It also checks the original
positions and fills of the SMIL and CSS markers.

## Import subset

- Unconditional document-local `<style>` text and CDATA are read before
  any geometry or paint resolution. Presentation attributes are the
  lowest priority, followed by stylesheet specificity and source order.
  Inline paint wins at equal importance. The resulting attributes flow
  through the existing group inheritance, opacity and local gradient code.
- Selectors can be comma lists of type, universal, class and ID selectors
  or compounds such as `path.ink.highlight` with at most one ID. Class
  and ID names are case-sensitive. Type names use the importer's
  case-insensitive tag normalization. Unsupported list members are skipped.
- The paint keys are fill, fill-rule, fill-opacity, solid stroke,
  stroke-width (unitless, px or normalized viewport percent), stroke-opacity,
  opacity, stop-color and stop-opacity. CSS stroke cap, join, dash array and
  dash offset use the same editable stroke fields as presentation attributes.
  Invalid stroke declarations do not override earlier valid CSS. The Pen
  picker keeps the measured zero-phase policy; ordinary SVG import does not.
- This is not general CSS. It does not evaluate combinators, attribute
  selectors, pseudo-selectors, CSS escapes, variables, CSS-wide keywords,
  conditional stylesheets, at-rules or non-paint rules. Inline display and
  transform retain their existing importer path. There is no external
  loading, animation, rasterization or retained stylesheet. Local fill
  references can use the existing gradient path. Unsupported paint servers
  use an authored solid fallback if present.
- The stylesheet budget is 64 KiB per SVG and 512 accepted selectors.
  Selectors and supported values are capped at 128 bytes and 4 KiB
  respectively. Oversized stylesheet blocks are skipped.

## Reproduce

On the R260 commit, source-only checks are:

```sh
git diff --check HEAD^ HEAD
shasum -a 256 docs/testing/r258-svg-complex/complex-paint.svg
rustfmt --edition 2021 --config skip_children=true --check \
  crates/op-editor-core/src/svg_import.rs \
  crates/op-editor-core/src/svg_import/{css_tests,style,stylesheet,xml}.rs
```

From the integration worktree, run the new regressions along with the
existing import tests using its existing Cargo target:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core svg_import
```

The integration passed 39 import tests and 49 SVG exporter tests as well
as vector reopen and the optimized Web picker at DPR 1 and 2. The app's
real Inspector edited the imported class fill, kept the purple stroke,
and restored the original colour with one Undo. Both paints were still
present after Save and a cold reopen. [Runtime and pixels](../r259-svg-stroke/README.md#optimized-web-editor)
