# Linked library is different from importing a kit

The published Pen [Button and Card example](https://docs.pen.dev/design-systems/build-a-design-system)
contains a source library and a separate consumer. The download was examined
as JSON only. It was not executed, unpacked into the workspace, or copied into
the project.

| Observed file | Evidence |
| --- | --- |
| Example archive | 1,364 bytes, SHA-256 `6e66829a3edf4d998bc85ac25217c56967e5cfc7c2d76c92bab91a3dc3c0ebb0` |
| `starter.lib.pen` | 2.17, one `Theme` axis, six unqualified variables, no imports. SHA-256 `214fd1a36c71caca80435a9d3c2769998b73f479502bde48b50ead50a26ffdf1` |
| `consumer.pen` | 2.17, `imports.v` is the relative name of the library. Two instances target `v:C9A2z`. A Dark override uses the namespaced axis `v:Theme`. Both instances carry namespaced descendant overrides. SHA-256 `8164d8b371606df2022c7a30ff68fc0cb2c96a96b4d5de718efd80d0e5c2ad43` |

The [format reference](https://docs.pen.dev/for-developers/the-pen-format)
documents the alias-to-relative-URI import map. The example gives exact
serialization of refs, themes and overrides that the schema alone does not
show. Pen's [library workflow](https://docs.pen.dev/design-systems/design-libraries)
reloads inherited values on reopen after a source change, while retaining
what the consumer explicitly overrides.

OpenPencil's current UI-kit browser copies layers. The existing
`op_pen_loader::library` merge puts copied masters on a Components page,
then adds variables and themes by name. It is not an external alias
relationship. The canonical Jian document does not declare the Pen imports
map. A compatible path must resolve namespaced source definitions for
rendering, keep consumer refs and overrides in the authored document, and
persist the connection separately from a copied render tree.

R160 starts with a file-format witness and a data-only pipeline. Accept an
explicitly supplied library source and use two different aliases with a
colliding source ID. Preserve both addresses and the instance override
through a round trip. Reload a changed library and observe inherited style
change without rewriting the consumer. Report a missing source rather than
silently converting the instance into a copy. Host file access, the Libraries
picker and reconnect UI are later gates, not established by this witness.
