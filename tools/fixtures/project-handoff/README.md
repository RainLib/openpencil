# Map a selected Frame into an existing project

This is a local handoff, not a generated storefront. The consumer is the
[NOVA HTML/CSS integration fixture](../../../crates/op-html/tests/fixtures/nova_store.html) already used in `op-html` desktop and
mobile tests. We change only a copy of that fixture. Its `.product` Card,
`.price button` Button, CSS, and other products remain the existing project
source. The adapter supplies props to one instance and adds a local bag receipt.

## Replay

Build `op` and `op-host-web-server` with `cargo build --locked -p op-cli -p op-host-web-server`.
Use the repo's `bash tools/check-wasm-bundle.sh` if the web editor bundle needs
building. Work from the repository root.

```sh
handoff_dir=$(mktemp -d)
cp tools/fixtures/project-handoff/nova-card.op "$handoff_dir/nova-card.op"
OPENPENCIL_DEV_PROFILE_DIR="$handoff_dir/profile" \
  target/debug/op-host-web-server --serve-web 39322 "$handoff_dir/nova-card.op" --host 127.0.0.1
```

Open `http://127.0.0.1:39322/`. Select the `NOVA · Product card` Frame in
the layers panel. Optionally edit `Description` in the editable `.op` fixture.
For the acceptance copy, this was changed to “Quiet focus on the commute”.

In a second terminal with `handoff_dir` pointing at the same directory:

```sh
repo_dir=$PWD
mkdir -p "$handoff_dir/web/before" "$handoff_dir/web/after"
cp crates/op-html/tests/fixtures/nova_store.html "$handoff_dir/web/before/"
cp "$handoff_dir/web/before/nova_store.html" "$handoff_dir/web/after/"
op_bin="$repo_dir/target/debug/op"
"$op_bin" --port 39322 selection > "$handoff_dir/selection.json"
curl -fsS http://127.0.0.1:39322/api/mcp/document > "$handoff_dir/document.json"
node tools/project-handoff.mjs "$handoff_dir/document.json" "$handoff_dir/selection.json" \
  tools/fixtures/project-handoff/nova-mapping.json "$handoff_dir/web/before/nova_store.html" \
  > "$handoff_dir/web/after/nova-card.json"
(cd "$handoff_dir/web/after" && git apply --check "$repo_dir/tools/fixtures/project-handoff/nova-project.patch" \
  && git apply "$repo_dir/tools/fixtures/project-handoff/nova-project.patch")
cp tools/fixtures/project-handoff/nova-card.mjs "$handoff_dir/web/after/"
python3 -m http.server 39320 --bind 127.0.0.1 --directory "$handoff_dir/web"
```

Compare `/before/nova_store.html#products` and `/after/nova_store.html#products`
at `http://127.0.0.1:39320`. The middle card's title and description come from
the selected OP Frame. The existing `+` Button shows a visible local receipt and
advances the bag badge from 2 to 3. No checkout, account, or outside service runs.

Read `nova-project.patch`, `nova-card.mjs`, and the generated `nova-card.json`
together in a review. Confirm that the product CSS still consumes `--ink`,
`--muted`, and `--blue`, and that the other two cards did not change.
Run `node --test tools/project-handoff.test.mjs` for the mapping and patch tests.

## Reuse in a different project

Find the project's existing component and public props before mapping any
slots. Change the manifest to point to one selected Frame, its descendant
text layers / button names, and the intended project CSS custom properties.
Then wire those props into a copy of the existing component. The tool only
reads OP and the project style inputs and prints reviewable data. It refuses
missing or ambiguous slots, different pages, or a mismatched token. This
example supports scalar six-digit color tokens with one literal value per CSS
property. It does not generate framework imports, reconcile theme variants, or
write tokens back to the project or its design.
