# FieldCraft: the volume mesher of simulation studies

The analysis mesher (`core/tetmesh`, mitcad#2630) fills a body's closed
surface triangulation with quadratic tetrahedra using FieldCraft's mesher:
its constrained Delaunay tetrahedralisation with the boundary recovered
and robust predicates, Delaunay refinement to a size field interleaved
with smoothing, the improvement of the worst elements, and tet10 elements
with their boundary mid-edge nodes on the faces' exact surfaces. The
owner's decision of 27.11.2026 (mitcad#2630): the tet meshing of
mitcad#1335 uses FieldCraft's mesher on a surface MitCad makes from its
bodies instead of waiting for the model's own kernel (mitcad#1767).

- Source: https://github.com/tangency-labs/fieldcraft (an open-source CAE
  application in Rust), nightly tag `v0.10.1-nightly.20261211.308.1`,
  commit `dbb53a530d0bc577d89ce1a2c39973b3c30b9151` (11.12.2026,
  "testkit: midsurface corpus parts and the mesh.shell baseline, tri3 and
  quad4"; mitcad#4667). A nightly and not a release: the release v0.10.1
  (`6058f82a`, 8.12.2026) lacks the all-quadrilateral shell meshes, the
  shell's orientation field, the quadrilateral warp and the planar
  triangulation's super-triangle fix the shell meshes of the simulation
  line need, and no release contained `dbb53a53` when it was taken
  (15.12.2026). Its crates' version is the workspace's, 0.10.1.
- Earlier copies: release `v0.9.1`, commit
  `e7b62333049ea788043becac7cf16c454f9b75e0` (30.11.2026; mitcad#3240);
  before it (mitcad#2630) branch `develop`, commit
  `70eb92014b1ed0a4239ae90ef80b6c23cdfb6aae` (27.11.2026, first released
  in v0.9.0). From that commit to v0.9.1 only `crates/model/src` changed.
- Licence: MIT OR Apache-2.0, Copyright (c) 2026 FieldCraft contributors;
  used under MIT. Both licence texts are here (`LICENSE-MIT`,
  `LICENSE-APACHE`, copied from the repository; the same blobs at
  `dbb53a53` as at v0.9.1, re-checked for mitcad#4667). FieldCraft's own
  attributions (its `NOTICE` and `ATTRIBUTION.md`) concern the rest of its
  repository: these crates' code is FieldCraft's own, written from the
  papers its module documentation cites, and the only data file
  (`crates/model/data/materials.json`) is its own curation of published
  material values, listed in its `ATTRIBUTION.md` under MIT OR Apache-2.0
  (unchanged at `dbb53a53`; the only third-party code its `ATTRIBUTION.md`
  names in these crates is that of their tests, which are not built here).
- Why vendored and not a git dependency: the licence policy keeps copied
  code in `third_party/` with its licence (docs/development.md), cargo-deny
  admits crates from crates.io only (`core/deny.toml`), and a build fetches
  nothing beyond crates.io.
- The Rust they need: edition 2024 and Rust 1.95 or newer (FieldCraft
  builds with 1.99.1); MitCad's toolchain is 1.99.0 (`rust-toolchain.toml`).
- Their dependencies, all from crates.io under MIT or Apache-2.0 (checked by
  cargo-deny with MitCad's): `thiserror`, `libm`, `serde`, `serde_json` and
  `rayon` (with `rayon-core`, `crossbeam-deque`, `crossbeam-epoch`,
  `crossbeam-utils` and `either`). Nothing of them links C or C++ code.

## What is here

| Here | FieldCraft's | Git object at the commit |
|---|---|---|
| `crates/mesh/src` | `crates/mesh/src` (fieldcraft-mesh) | `076ca1c3b3bdef18ff190f858e2ee4007eb3f9b4` |
| `crates/model/src` | `crates/model/src` (fieldcraft-model) | `bc7b0ca4be9720290be9a0e22e1ed6e76865b70c` |
| `crates/model/data` | `crates/model/data` | `a4eb7a9f2d24f1611a516c7cb3b885ba4015f375` |
| `crates/parallel/src` | `crates/parallel/src` (fieldcraft-parallel) | `f93a3d0f82c1fe87ef447f3c8248821da32a5830` |
| `LICENSE-MIT` | `LICENSE-MIT` | `39ab0d960ac1338acfbd8a13d3c40e3c458c6dd4` |
| `LICENSE-APACHE` | `LICENSE-APACHE` | `f433b1a53f5b830a205fd2df78e2b34974656c7b` |

The folders are FieldCraft's git trees and the licence texts its blobs at
the commit, unchanged: `git ls-tree dbb53a53 <path>` in FieldCraft's
repository gives the objects above, and the test
`core/tetmesh/tests/mesher/vendored.rs` recomputes them from the files here
(git's object hashing, in the test itself) and fails when a file differs,
was added or is missing; it reads the hashes from this table. Each crate's
`Cargo.toml` is MitCad's: FieldCraft's manifest with the values its
workspace gave written out (version 0.10.1, edition 2024, the licence, Rust
1.95), `publish = false`, and without the dev-dependencies of FieldCraft's
own tests (which are not built here; the crates' `tests/` folders are left
out). FieldCraft's workspace turns on `serde_json`'s `raw_value` feature
since v0.9.1 for crates not vendored here; these crates do not use it, so
the manifest of fieldcraft-model keeps only `float_roundtrip`. The crates are path dependencies
of `core/tetmesh` only, not members of MitCad's workspace, so they keep
their own lint settings and are not linted as MitCad's code. `cargo fmt
--all` does reach them: `rustfmt.toml` here is FieldCraft's own (its
repository's), so their sources stay as FieldCraft formats them.

## Since v0.9.1 (mitcad#4667)

What changed for MitCad: nothing in the volume mesher; new shell meshers
the simulation line can now call. In detail, from the review of
`git diff e7b62333..dbb53a53 -- crates/mesh crates/model crates/parallel`
(58 commits on these paths, 78 files, 23 of them new, none removed):

- No unsafe code (the three crates keep `#![forbid(unsafe_code)]`), no build
  script, no process, network, file or environment access, and no new
  dependency: FieldCraft's three crate manifests are the same as at
  v0.9.1 but for the workspace's version (0.10.1, written into MitCad's
  manifests and `core/Cargo.lock`); the new sources use only `thiserror`,
  `libm`, `serde` and `serde_json` (`num-*` and `robust` only in their
  tests, not built here). Rust 1.95 and edition 2024 as before.
- The tetrahedral mesher's sources are the same (`cdt`, `delaunay`,
  `surface`, `size`, `relax`, `transition`, `tet`, `block` and the
  transfinite functions `block` uses), except `tet/geometry.rs`: its
  projection target is built by a constructor it now shares with open
  surfaces (`Tessellation::of_faces`, `6ad42f3b`; the same target for a
  closed surface) and its bounding-box tree is visible in the crate for
  the shell imprint (`6a2cc6dc`). fieldcraft-parallel is unchanged. What
  MitCad calls (`cdt::tetrahedralize`, `surface::BoundarySurface`,
  `size::LocalSize`, `tet::canonical::CanonicalSoup`, `tet::quality_mesh`,
  `tet::tet_quality_stats`, `tet::geometry::AnalyticSurface`,
  `quality::element_validity`, `block::block`, `progress::scoped` and the
  error types) keeps its signature; the moves of `c74058de` (the chordal
  tolerance bounds `MIN_RELATIVE_TOLERANCE` and
  `DEFAULT_RELATIVE_TOLERANCE`, the geometry frame's lengths in
  `units`, `short` and `listed`) only add items here, from FieldCraft's
  engine, which is not vendored. So `core/tetmesh` and the study's mesher
  (`core/model/src/simulation/mesher.rs`) need no change, the volume
  meshes are the ones v0.9.1 made, and the verification cases'
  references stay (their recipes and references in FieldCraft's
  `tests/oracle` are the same at `dbb53a53`).
- fieldcraft-model's `ElementKind` gains `Beam3` and `Pyramid13`, added
  after the others; MitCad compares it with `Tet10` only. The model also
  gains amplitudes, bonds, connectors, fluid regions, part instances,
  harmonic and implicit dynamic steps and live progress series, which
  MitCad does not use.

What the simulation line (mitcad#3280, mitcad#3881) can use now:

- `fieldcraft_mesh::shell::shell_mesh`: shell meshes of the faces of
  surface bodies, the midsurfaces shell elements are made on, in
  triangles (`ShellKind::Tri3`, `6a8f9370`) or all quadrilaterals
  (`ShellKind::Quad4`, `9c33263a`), conforming wherever faces and bodies
  share an edge (each curve keeps its ends and its nodes on both sides),
  free edges near another face imprinted on it, the exact surfaces of
  `AnalyticSurface` used where known; `ShellMesh` carries the triangles,
  the quadrilaterals, their faces and the curves.
- `fieldcraft_mesh::shell::field::cross_field`: a deterministic
  orientation (cross) field over a whole shell, following its curves and
  curvature, with its singularities (`ff9b4535`); for element material
  axes or aligned quadrilaterals.
- `fieldcraft_mesh::shell::shell_quality` and `quality::Metric::Warp`:
  the shell mesh's spreads of corner angle, scaled Jacobian and warp
  (Robinson 1987, `437c323c`), its share of regular vertices and its size
  efficiency.
- `tet::geometry::Tessellation::of_faces`: projection onto the faces of
  an open surface.
- `quad::curved`: all-quadrilateral meshes of a curved face on given
  boundary nodes, and the planar triangulation without the leftover
  corners of its enclosing triangle (`f0f0baf9`), which the quadrilateral
  meshers use.
- fieldcraft-model's `ElementKind::Beam3`, the three-node beam
  (`59e9d2f7`), for the curved and quadratic beams of a beam model.

## Using another version

A vendored crate changes only by a reviewed upstream diff named in the
commit (docs/development.md, licence policy): take a release tag (a later
`develop` commit only for a fix the mesher's tet paths need, said in the
commit), read `git diff <old>..<new> -- crates/mesh crates/model
crates/parallel` in a clone of FieldCraft (without running its code or
build scripts) for unsafe code, build scripts, process or network use and
new dependencies, and name the old and new commit and what the review
found in the commit message. Copy the three crates' `src` (and
`crates/model/data`) of the new commit over these (`git archive <new>
<paths> | tar -x`, a file removed upstream removed here too), compare the
manifests with FieldCraft's for new dependencies (a new one passes
cargo-deny first), write the commit and objects above, and run
`core/tetmesh`'s tests (the hash test and the reference cases among
them). Nothing outside `core/tetmesh` uses
FieldCraft's types (there: the mesher in `src/fieldcraft.rs`, its size
field in `src/field.rs`, the stages of its `tet::quality_mesh` in
`src/quality.rs`, which runs them on MitCad's own field and is compared
with the new `quality_mesh`, its coarsening, smoothing, topological pass and
improvement written again for several cores in `src/smoothing.rs`,
`src/removals.rs` and `src/improving.rs`, its snapping to the surfaces in
`src/smoothing.rs` and `src/smoothing/skin.rs`, and its quadratic elements and
their measures in `src/quadratic.rs`, whose tests compare each with the
vendored one, its validity test in `src/certified.rs`, which proves most
elements valid by the same bound first, its quality measures in `src/checks.rs`
and its cancel flag in `src/volume.rs`), so a change of its interface is
met there.

## Upstream checked on 21.12.2026 (mitcad#5842)

`develop` at `785104db` (18.12.2026; release v0.11.0, `37c79089`,
15.12.2026), 226 commits after the vendored `dbb53a53`. The licence texts
are the same; `ATTRIBUTION.md` changed only for files outside these
crates. In the three crates nearly all of the change (about 9 500 of
10 700 lines) is FieldCraft's own shell, quadrilateral, hexahedral and
swept meshers and their matching, none of which MitCad calls (it uses the
`tet`, `cdt`, `surface`, `size`, `quality`, `predicates` and `message`
modules, and `block` in a test), and `crates/model`'s units and virtual
faces. The tet mesher changed in one way that matters here: `b15a9bcf`
("tet improvement ends by its own rule, not at a pass cap") raises the
improvement's default pass cap from 10 to 200, the schedule ending after
three passes without progress. That setting is already in the vendored
copy (`ImproveOptions::max_passes`): `MITCAD_MESH_IMPROVE_PASSES=200`
(`core/tetmesh/src/fieldcraft.rs`) tries it on the reference bodies, for
the worst elements of mitcad#5558 against the time of mitcad#5585, before
any update. The copy is not updated for now: no other change touches the
volume mesher's quality, speed or robustness.
