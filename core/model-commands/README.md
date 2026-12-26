# mitcad-model-commands

The document's commands that nothing in the model calls (mitcad#6410): the
parameters, tables and configuration rows as CSV, Auto Fix and threads
fitted to their faces, a design object's dependencies, sketch blocks and
symbols in a sketch, projections, Trace Image, point cloud tools and
terrain, slicer presets and material import, occurrence folders and order,
Discard History, Convert to Features, render settings, copies of a design
file and URDF.

The crate sits above `mitcad-model` and below `mitcad-model-api`, so that
an edit of such a command recompiles this crate and the ones above it, not
the model. The model never depends on it, not in its tests either.

The commands are extension traits of `mitcad_model::Document` (and of
`DocState`, `…State…`): import `mitcad_model_commands::prelude::*` to call
them. A file's public methods are its `<File>Commands` trait, the crate's
own its `<File>Ops` trait (`crate::ops`). The types a command takes and gives
are at the crate's root, or in the module they had in the model
(`mitcad_model_commands::file::LinkedDesigns`).

A file lies at the path it had in the model and reads the model by the
same paths: the modules of the same name here (`document/mod.rs`,
`features` in `lib.rs`, ...) name what the files read. What of it is not
the model's API is public but hidden from its docs, under
`mitcad_model::internal::for_model_commands`.

The unit tests are beside the files and run as the ctest
`core.model_commands`, on the mock kernel; the tests through the JSON api
are in `core/model-tests` ([README](../model-tests/README.md)). Where a new
command goes: [code conventions](../../docs/development.md#code-conventions).
The files were moved by a script
([tools/model-commands-move](../../tools/model-commands-move/README.md)).
