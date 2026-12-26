# mitcad-model-cam

CAM on a document ([docs/cam.md](../../docs/cam.md);
[reference/manufacturing.md](../model-api/src/reference/manufacturing.md)):
the commands for machines, tools, setups and operations, hole finding,
turning, the playback and the stock simulation's queries, the setup sheet,
nests, fixtures and the programs posted.

The crate sits above `mitcad-model` and below `mitcad-model-api`
(mitcad#6409), so that a change in a CAM command compiles this crate and
the ones above it, not the model. The toolpaths, machines and posts are
`mitcad-cam`'s (`core/cam`), below the model.

- `src/document/cam.rs` and `src/document/cam/`: the document's CAM
  commands and queries.
- `src/cam/`: what only they and the api use: outlines, the thread forms,
  hole tools, tool files, templates, cutting data files and the simulation
  query's options. The module re-exports the whole of `mitcad_model::cam`,
  so `mitcad_model_cam::cam::…` names all of CAM.
- What the design file keeps of CAM (`CamState`, its machines, tools,
  setups, operations, nests and patterns) and the libraries' files that
  the model itself reads stay in `core/model/src/cam/`.

The document's CAM methods are extension traits of
`mitcad_model::Document`: import `mitcad_model_cam::prelude::*` to call
them. A file's methods are in two traits, `Cam<File>Commands` (public) and
`Cam<File>Ops` (this crate's), each with its signatures and documentation
above the `impl`; a new method goes into both the trait and the `impl`, a
new trait into `prelude` or `ops` in `src/lib.rs`. What they read of the
model's insides comes through `mitcad_model::internal::model_cam`.

The light check `model-layers` (tools/light-checks) refuses a CAM command
written in `core/model`, and a dependency that leads from the model or its
tests to this crate. The move out of the model was made by a script
([tools/model-cam-move](../../tools/model-cam-move/README.md)).

Tests: the crate's own beside the code (the test `core.model_cam`); CAM
through the JSON api in `core/model-tests/cam` (`core.model.cam`). The
feature `testing` counts the operations computed, for those.
