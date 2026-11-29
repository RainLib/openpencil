# R243 · Pen effect cut and full visual domain

To keep `.op`'s sequential effect stacks intact, the paint scene now keeps
Pen GLSL provenance explicitly. File serialization and shader source are
unchanged. An unavailable Pen shader still drops from projection without
reordering its neighbors. Existing rendering, timeline stamping, project
images, and motion-export image discovery can read either shader kind.

The retained R222 reference chunk (`bcd77ac45c3bd2f5ad4e6c827e231c76576af2674fe75f004973435c32563bbe`)
distinguishes **which paint to replay** from **where to draw it**. The
receiving shader is the last loadable shader before its binding cut. A
recursive Object capture chooses the preceding shader strictly before that
index. With no earlier shader, the reference uses ordinary source paint
and its combined layer blur. The same receiving node's full visual bounds
are used at every cut, not a prefix-dependent crop.

The reference expands each outer shadow from the same original silhouette
and combines layer-blur variance before applying its three-sigma envelope.
Backdrop blur is separate. The new planner keeps document logical size,
negative visual origin, output bounds, Object extent and SDF extent
separate, and never includes the outer camera clip or root transform.
The tests check child rotation, mirror, intrinsic clipping and hidden nodes,
independent outer shadows, full-crop sigma, and sequential mixed-stack
preservation. For 64 × 48 logical, the tested `[-11,-7]` visual origin and
80 × 60 extent at 2× produce a 160 × 120 capture and a 128 × 96 virtual
extent. Interactive zoom 0.2 at DPR 2 selects density 0.5.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --lib shader_effects
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib pen_effects
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib pen_sdf::binding
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop shader_catalog_host::tests
```

The four suites passed 7, 3, 4 and 2 tests in the existing Cargo target.

This is the projection and full-local planning slice. No production draw
path has been changed to replay this plan yet. In particular, the generated
Effect catalogue and normal document admission gates are unchanged. The
same-device Object/SDF replay, output composition and effect-stack pixel
parity remain to be exercised in both hosts.
