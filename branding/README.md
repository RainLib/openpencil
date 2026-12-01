# OpenPencil brand assets

`openpencil-mark.svg` is the editable brand master. The outer form suggests
an open P, with a separate diagonal pencil nib. The mark stands alone in the
editor and extension chrome. `openpencil-app.svg` adds the dark launcher tile.

From the repository root:

```sh
uv run --script scripts/generate-brand-assets.py
uv run --script scripts/generate-brand-assets.py --check
```

The generator writes the title-bar vector, browser and sign-in assets,
launchers, extension and plugin exports, and a digest manifest used by the
packaging checks. Tool, file-type, and provider icons are independent.
