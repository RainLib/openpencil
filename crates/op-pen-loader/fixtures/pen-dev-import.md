# pen.dev import fixtures

- `pen-dev-2.21-flat.pen` covers the former single-canvas wire format, including mixed flow and absolute layers, variables, stroke, and image fill.
- `pen-dev-2.26-pages.pen` extends the two-page overlapping-rectangle reproduction. It adds a cross-page component, a descendant override, relative image paths, and an unnamed empty page. The page order is Artwork, 组件, Page 3. Blue is above red on Artwork. `overlay-b` is above `overlay-a` without reversing the flow children, and `over` is above `under` in the group.
- `pen-dev-2.26-unsupported.pen` exercises static frame fallbacks for script, browser, variants, and an unknown kind. Variant refs keep their target and show the static set, not a selected variant. An external library ref keeps its original target but does not load the library.

All fixtures can be opened via File → Open on Desktop or Web. The shared loader keeps the relative image strings as authored. Opening this fixture does not add a base path or a new asset resolver. Layer diagnostics include the original node ID and JSON Pointer and are written to Desktop stderr and the Web console. The CLI exercises the same loader with `cargo run -p op-pen-loader --bin pen2op -- INPUT.pen OUTPUT.op`.

The [pen.dev 2.26 file format](https://docs.pen.dev/for-developers/the-pen-format) defines pages as root `children` nodes. These are ordered canvases, so only each page's layer list is converted to OpenPencil paint order.
