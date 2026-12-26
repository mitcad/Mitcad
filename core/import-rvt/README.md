# mitcad-import-rvt

The `.rvt` import (mitcad#274, mitcad#275, mitcad#333): a project's
building elements, read by [`mitcad-rvt`](../rvt/README.md), as a MitCad
design, one component per level, generic over the model's `Kernel`
(`mitcad-ffi` runs it with OCCT: `core/ffi-imports/src/rvt_import.rs`, the
`import_rvt` command, `mitcad-cli import-rvt`). The crate docs
(`src/lib.rs`) describe what comes in how.

| Module | What it holds |
|---|---|
| `lib.rs` | `import_rvt`, `RvtOptions`, the report, links and IFC links, the IFC reference check (`Reference`, `reference_openings`). |
| `plan`, `footprint` | Walls, floors, roofs, ceilings, columns, beams, stairs and rails rebuilt from their parameters as IFC geometry items, built with the IFC import's builder. |
| `geometry` | The meshes of the geometry the file keeps of an element. |
| `properties` | Elements' properties (mitcad#496). |

It depends on `mitcad-import-ifc` (its builder, meshes, transforms and the
IFC import of links and references) and `mitcad-import-base` (the
progress, the default geometric tolerance), not on the `.f3d` replay.

Tests: `cargo test -p mitcad-import-rvt` (ctest `core.import-rvt`): the
unit tests in `src/`, and `tests/corpus/` (one test binary), which reads
`MITCAD_RVT_CORPUS` and skips without it. Its tests are in `main.rs`, one
per project: each reads its project once and runs every check of it
(`project.rs`, mitcad#6058), also after one has failed, and prints each
one's time. The checks are the functions of `rvt_corpus.rs`,
`rvt_rails.rs` and `rvt_mullion_trims.rs`; a new check of a project goes
into the project's list in `main.rs`, not into a `#[test]` of its own,
which would read the project again.
