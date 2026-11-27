# pen.dev import fixtures

- `pen-dev-2.21-flat.pen` covers the former single-canvas wire format, including mixed flow and absolute layers, variables, stroke, and image fill.
- `pen-dev-2.26-pages.pen` extends the two-page overlapping-rectangle reproduction. It adds a cross-page component, a descendant override, relative image paths, and an unnamed empty page. The page order is Artwork, 组件, Page 3. Blue is above red on Artwork. `overlay-b` is above `overlay-a` without reversing the flow children, and `over` is above `under` in the group.
- `pen-dev-2.26-unsupported.pen` exercises static frame fallbacks for script, browser, variants, and an unknown kind. Variant refs keep their target and show the static set, not a selected variant. An external library ref keeps its original target but does not load the library.

All fixtures can be opened via File → Open on Desktop or Web. The loader keeps the relative image strings as authored. These schema fixtures do not ship image files, so images remain placeholders until the matching project files are present. Layer diagnostics include the original node ID and JSON Pointer and are written to Desktop stderr and the Web console. The CLI exercises the same loader with `cargo run -p op-pen-loader --bin pen2op -- INPUT.pen OUTPUT.op`.

For a real project with `board/design.pen`, `board/assets/card.png`, and images in `shared/`:

- Desktop File → Open automatically resolves `./assets/card.png` under `board/`. Use File → Link Project Assets and choose the project root to permit `../shared/`.
- A browser File → Open grants only the design file. Use File → Link Project Assets to choose a folder containing that file and its images. If the same filename appears twice in the chosen folder, pick the correct narrower root or remove the ambiguity. The browser grant is for the current document session and is not written into the design.
- Web file-bound opens use the design's directory by default. For the parent project use `op-host-web-server --serve-web 3100 /path/to/project/board/design.pen --asset-root /path/to/project`. Project bindings are sent to the loopback editor, an origin explicitly allowed by `OPENPENCIL_WEB_ALLOWED_ORIGINS`, or a managed supervisor. The online daemon does not read project folders.

Keep the design and images in the same relative locations when moving or saving a copy. Save preserves the links, while visual export includes the images currently resolved in the editor. Missing or disallowed images remain placeholders. No local root or resolved image bytes are added to the saved design.

The [pen.dev 2.26 file format](https://docs.pen.dev/for-developers/the-pen-format) defines pages as root `children` nodes. These are ordered canvases, so only each page's layer list is converted to OpenPencil paint order.
