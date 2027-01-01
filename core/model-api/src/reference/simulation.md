# Simulation

The model API reference of simulation studies: structural, thermal, modal, buckling, nonlinear and topology studies, their meshes, conditions, contacts, bolts, beams and shells, solving and results. [README.md](README.md) lists every topic file.

## Topology studies: directions, milling and safety

More of [Topology studies](#topology-studies)
(the optimiser in `mitcad-fea`'s
`topology/`, its notes in `core/fea/README.md`, "Topology optimisation").

- **Directions off the axes:** `extrusion`, `milling` and `overhang`'s
  `build` take a vector `[x, y, z]` in the design's coordinates (its
  length does not matter; a zero one is refused: `Arm: the milling
  direction must not be zero`) besides the axis names, which stay as they
  were: `{"extrusion": [1, 0, 1], "milling": [0, 0.5, -1], "overhang":
  {"build": [0, 1, 1], "angle": 45}}`. On the voxels a direction runs
  through layers across the grid axis it runs most along; an extruded
  design is the same along lines of that direction, a milled one grows
  along them, and a printed voxel rests on the voxels of the layer below
  within the overhang cone about the build direction. The build plate is
  the plane across the build direction through the design space's lowest
  voxel.
- **Two-sided milling:** `"two_sided_milling": true` beside `milling`: the
  tool comes from both ends of the direction, so every void opens towards
  one of them (along each line the density rises and then falls).
  Without `milling` it is refused (`Arm: two-sided milling needs a milling
  direction`).
- **Minimum safety factor as a constraint:** `min_safety_factor` holds the
  design's stresses under the material's yield strength over it during the
  optimisation: the design voxels' von Mises stresses (the solid's scaled
  by the square root of the density, so that a void carries none), their
  P-norm (P = 8) scaled to the largest, as a constraint beside the volume,
  with sensitivities by one more solve per load case, and the method of
  moving asymptotes as the update (`update` `mma`). The voxels kept around
  the supports and loads are left out (their held and loaded points have
  no finite stress). The results give each iteration's largest stress
  (`history[].stress`) and the limit (`stress_limit`); the checked shape's
  `min_safety_factor` says whether the body made of it reaches the
  factor. The volume and the stress are both constraints the method may
  relax (its elastic variables): when the limit cannot be met within the
  volume fraction, the design takes more material than the fraction
  rather than stopping, and the history shows both. A material without a
  yield strength is refused (`a minimum safety
  factor needs the material's yield strength`, in `simulation_check` and
  when solving).
- **Kept bodies and obstacles by their occurrences** (as the study's bodies
  are): an obstacle is where its occurrence
  places it: the path given (`{"body": "F9.b0", "occurrence": "O1/O4"}`),
  else its component's first placement; so a component placed twice may be
  studied in one placement and kept empty in the other. An obstacle in a
  placement the study analyses is refused (`Arm: obstacle Bolt is one of
  the study's bodies in the same placement: keep it out of the study`).
  A kept body without a path keeps the body in every placement the study
  has it in, with one only that placement (`Arm: kept body Arm is not one
  of the study's bodies in that placement` when the study does not have
  it there). Moving an obstacle's occurrence makes the results out of
  date.
- **The shape's check** is unchanged: the body is compared with the
  design cut at the threshold on its voxels (`check.voxel_compliance`).

Tests: `core.fea` (the MBB beam of the 88-line paper discretised as the
paper does, held within 1 % of its published compliances on 60 × 20 and
150 × 50 elements and rising with the mesh as published; oblique
extrusion, milling and build directions, two-sided milling, the stress
measure's and the pipeline's sensitivities against differences, the
method of moving asymptotes on problems with known optima, a
stress-limited cantilever, the results file); `core.model`
(`simulation::topology_tests`: the file form with vectors, two-sided
milling and placed bodies, the refusals, the key following an obstacle's
placement, a solve with a minimum safety factor).

## Simulation: the solving device

Which device solved a study, on the compute backends of
[Simulation: the GPU](#simulation-the-gpu).

- **The device in the results:** `simulation_results` and
  `simulation_mesh` answer `solver` with `device` beside `method`, `dofs`
  and `memory`: `"CPU"`, or the GPU's adapter with the graphics interface
  it ran through, such as `"NVIDIA GeForce RTX 3060 (Vulkan)"`, `"… (Metal)"`
  or `"… (DX12)"` (a software adapter: `"llvmpipe (…) (Vulkan, emulated on
  the CPU)"`). The direct solver, modal and buckling analyses and
  topology optimisation's voxel solves run on the CPU; a topology study
  with its shape checked names the check's device. The results file
  keeps it (format version 10); results of an older version are solved
  again.
- **The CPU in the GPU's place:** when the GPU's memory did not hold the
  study, the CPU solves it: `device` is `"CPU"` and `solver` has `fallback`,
  `{"device": <the GPU's name>, "reason": "memory"}`, which is left out
  otherwise. The results file keeps it (format version 19).
- **Where it is shown:** Show Mesh's note ("Solved on CPU by the direct
  solver, 3600 unknowns") and the report's mesh paragraph ("…; the
  solver's unknowns: 3600, solved on CPU."). With `fallback` both, the
  message after a solve and Results' note add "The study did not fit in the
  memory of …, so the CPU solved it."
- **The GPU check:** the ctest `core.fea_gpu`
  (`core/fea/gpu-check.cmake`) runs core.fea's `gpu_backend` tests and
  core.tetmesh's `gpu_backend_matches_the_cpu_on_the_phase_1_cases` with
  `MITCAD_FEA_REQUIRE_GPU` set, so a lost adapter fails instead of
  skipping. On Linux it finds a Vulkan driver itself; elsewhere the
  variable is set by hand (`hardware`: a hardware GPU, not an adapter
  emulated on the CPU), and without it the check is reported as skipped.
  It writes a record of the adapter, each comparison's largest relative
  difference and the verdict (`docs/development.md`, "The GPU comparison
  on a real adapter").

Tests: `core.fea` (`solver::gpu_backend`: each solution names its device;
`thermal::conduction`: the direct solver's `CPU`; the results file round
trip with a device), `core.model_api` (the report's mesh paragraph),
`cli.simulation_glyphs_sections` (the bracket's `solver.device` in
`simulation_results` and `simulation_mesh`), `cli.simulation_gpu_full`
(`fallback`, and the refusals).

## Simulation: copies, contours and views side by side

More of the views of a solved study and of its conditions.

- **Copy Study:** `copy_simulation_study` `{name, new_name}` adds a study
  with the same type, bodies, settings, materials, supports, loads,
  contacts and probes, named `new_name` or `<name> Copy` (`<name> Copy 2`
  and on when taken); its mesh and results are not copied (the session's
  results are [the study's own](#simulation-whose-results-they-are);
  a results folder may still serve the same inputs to its solve). Answers `name`; one undo step (`Add Bracket
  Copy`); a name in use is refused (`a simulation study Stiffer exists`).
- **More contours:** `simulation_field`'s `quantity` also takes
  `stress_xx`, `stress_yy`, `stress_zz`, `stress_xy`, `stress_yz`,
  `stress_zx` (MPa), `mid_principal` (MPa), `strain_xx` … `strain_zx`
  (no unit; the shear ones engineering shear strains γ, twice the
  tensor's), `equivalent_strain` (√(⅔ e′ᵢⱼ e′ᵢⱼ), no unit) and
  `safety_factor` (each node's body's yield strength over its averaged
  von Mises stress, at most 100, no unit, and `or_more` says so: that value
  stands for itself and everything over it, as 10 does in a print's
  `print_safety`, `material_safety` and `layer_safety`; `null` in `values` and at a probe
  on a body whose material gives no yield strength, which `min` and `max`
  leave out; refused for mode shapes and when
  no body's material gives a yield strength). Strains and the safety
  factor are refused in words on results with beams and shells, which keep
  stresses only. Probes read them as the field does.
- **Iso-surfaces:** `iso` (at most 8 values in the quantity's unit) answers
  `iso`: each `{value, points}`, the triangles where the quantity equals the
  value inside the bodies (each tet10 cut into eight linear tetrahedra,
  marching tetrahedra), nine numbers a triangle, at the nodes as drawn;
  temperatures and heat fluxes too; refused for contact results.
- **Undeformed outline:** `outline: true` answers `outline`: the
  undeformed surface's edges where it turns by more than 30°, six numbers a
  segment.
- **Side by side:** `beside` `{study, load_case}` (one of them at least)
  shows the other load case or study beside: its points moved along X past
  the first's with a gap of a fifth of its width, the same deformation
  scale, one `min` and `max` over both, iso-surfaces and outlines of both;
  `beside` in the answer (`study`, `load_case`, `current`: whether the
  other's results are of the design as it is now, `offset`,
  `from_triangle`). Refused with a section, and when the other has no
  results.
- **Legend range and bands:** the view's own (the app's Results panel:
  Range Automatic or Fixed, Bands), not the query's.
- **Deformation ×N:** `scale` N (the panel's Times N).
- **Meshing time:** the mesh information's bodies give `seconds` (each
  body's meshing, a converging study's last meshing), in
  `simulation_results`' and `simulation_mesh`'s `mesh.bodies`, Show Mesh's
  note and the report's mesh table ("Meshing time").
- **Directions in a coordinate system:** a support or load takes `frame`:
  `{"coordinate_system": "F12"}` (a Coordinate System feature, placed by its
  component's first placement) or `{"occurrence": "O1/O4"}` (a component's
  axes where the path places it). A force's, a remote load's force and
  moment, a bearing load's force, gravity's acceleration and a
  displacement support's axes are given along its axes, a remote load's
  point in its coordinates; axes picked on the geometry stay the design's.
  The study is turned into the design's axes when it is keyed, solved and
  its glyphs drawn, so moving the coordinate system makes the results out
  of date. Refused: a pressure or a moment about an axis, a fixed,
  frictionless or pin support given one; both or neither of the two; a
  coordinate system that is not there (`load Tip: its coordinate system:
  …`, also among `simulation_check`'s problems when it is deleted later).

Tests: `core.fea` (`solver::results_io`: the components, strains, the
equivalent strain, an iso-surface across a bar of the right area, the
block's outline; `iso`'s unit tests), `core.model` (the meshing time in
the mesh information), `core.model_api` (the report's meshing time),
`cli.simulation_study` (Copy Study, a load in a coordinate system and its
glyph's direction, the refusals), `cli.simulation_glyphs_sections` (the
new quantities, iso-surfaces, the outline, a study beside another, the
refusals), `app.unit` (`simulation_results`: bands, a fixed range,
iso-surfaces, the outline and the results beside read, the legend and the
log line), `ui-simulate-test.sh` (Copy Study from the ribbon).

## Simulation: report views and a re-solve

The report (`core/model-api/src/simulation_report.rs`;
the app's side in `app/COMMANDS-2.md`, "The Simulate workspace: the report's
views"):

- **Pictures of the views chosen:** `simulation_report`'s `pictures` are the
  views the caller chose for the report, in their order (the app's Add View
  to Report: the result shown, its deformation scale, the camera and the
  section planes as the view shows them), or the current view when none was
  chosen. Each picture takes `legend` (optional): its legend in words, the
  shown range with its unit, the bands and the deformation's scale, written
  under its caption. More than one picture are numbered (`Picture 2:
  Displacement, Service`). `values` (optional) is a table under the picture,
  a row each, in the caller's words: `[{"name": "Highest", "value":
  "61.8 MPa"}]`.
- **On paper:** a table's headings are its `<thead>`, so that a viewer that
  prints the page repeats them after a page break; a value in a table is
  joined to its unit by a no-break space (U+00A0), which a program that reads
  the page's texts has to expect; a picture is at most as wide as the page.
- **A re-solve after a change:** a solved study
  whose design changes keeps its results readable with `current` false in
  `simulation_results`, `simulation_mesh` and `simulation_report`; the
  supports and loads on faces the change keeps stay on them, and
  `simulation_check` names the ones whose faces are gone. Solved again (no
  file in between), the results are the changed design's and current again.

| Extends | Fields | Result |
|---|---|---|
| `simulation_report` | `pictures`: also `legend` (text) and `values` (`{name, value}`, texts) per picture | as before |

Tests: `core.model.api` (`simulation_report.rs`: two chosen views numbered
in their order with their legends, an empty legend left out),
`cli.simulation_resolve` (`tools/cli/tests/simulation_resolve.json`: a
cantilever solved, made twice as long, its results, report and mesh out of
date with the support and load kept, solved again: current, its largest
displacement the longer beam's, within 5 % of beam theory and of the short
one's plus the difference), `app.unit` (`simulation_results`: a chosen
view's legend words), `ui-simulate-test.sh` (Add View to Report, the report
saved with it, Clear Report Views).

## Simulation: reference meshes and meshing time

The tools of the solver's and the mesher's checks (`core/model/src/simulation/reference_results.rs`,
`tools/mesher-reference/README.md`):

- **The finite element results on the reference meshes** (criterion 2):
  `simulation_mesh_body` takes `reference_mesh` (the path of a stored
  reference mesh, `<name>.mesh.json`: `nodes` in mm and `tets`, each four
  corners and optionally six mid-edge nodes, 0-based) and answers
  `reference_results`: the agreed study solved on that mesh with MitCad's
  solver, its elements split into eight once or twice first (into at most
  `split_elements`, 250 000 when not given) so that its own error stays out of
  the values, beside `body` alone, as the body itself is not meshed then
  (`study`: the held side's `axis`, `side`, `at`, `bed` in N/mm³ and the
  `gravity`; `max_size`, `bounds`, `nodes` and `elements` of the mesh as it
  came, `splits`, `moved`: the share the last split changed the largest
  displacement by, `max_displacement` in mm and
  `points`, each `at`, `displacement` in mm and `von_mises` in MPa), for
  the tool to store as `<name>.results.json`. Given `reference_results`
  (those stored results) instead, it solves the same study on its own mesh
  of the body and answers `reference_results` with `failures` (each value
  off by more than its tolerance, in words; none: within them),
  `max_displacement` and `points` as solved here. The agreed study names no
  faces: a steel body held on an elastic bed where it lies flat on its
  bounding box's lowest side along X, Y or Z, under gravity along the next
  axis, its displacements measured from the held side's own motion; the points lie
  inside the body, an element size from its surface and away from the held
  side. Held to: the displacements within 1 % of the reference's largest,
  the von Mises stresses within 3 % of the reference's at the point (a
  tenth of the points' largest at least). Refused in words: a mesh file
  that cannot be read, no `max_size` with `reference_mesh`, a tet that is
  flat or names no node, a body lying flat on no side of its box, a mesh with
  too many elements to split, one whose largest displacement the splits do not
  settle within the 1 %, stored results without the study's `bed`. A body
  whose box is more than an element size from the reference's is a failure
  ("not the same body or not in the same place").
- **Meshing time:** `simulation_mesh_body`'s `seconds` are the body's
  surface from the kernel and its volume mesh together: what
  `tools/mesher-reference/speed-compare.py` times against the reference
  mesher (criterion 3, on request).
- **The 10 s and Cancel limits** are asserted by the ignored tests of
  `core/model/src/simulation/speed_tests.rs`, run on request on the
  reference machine.

| Query | Fields | Result |
|---|---|---|
| `simulation_mesh_body` | also `reference_mesh` (a file path; with it `split_elements`, a number) or `reference_results` (the stored results) | also `seconds`; `reference_results` |

Tests: `core.model` (`simulation::reference_results`: a stored mesh read as
oriented quadratic tetrahedra with shared mid-edge nodes and its boundary,
the agreed study's held side and gravity, the agreed points inside a bar,
the same mesh within the tolerances, results made a tenth larger named, a
body of another box refused; `simulation::reference_split`: the split keeps a
curved element's shape, a quadratic stress read exactly), `core.model.analysis`
(`simulation_reference_mesh_7318_tests`: the study on a stored mesh answered
without meshing the body, a round one's refusal and that of a mesh too large to
split), `cli.mesher_reference` (with
`MITCAD_MESHER_REFERENCE`: each body's stored results compared when its
index entry names them; the bodies without results named in a line of
their own).

## Modal and buckling studies

Modal and buckling analysis (the
settings in `core/model/src/simulation/eigen.rs`, the analyses in
`core/fea/src/modal.rs`). A study's `kind` is `static` (the default),
`modal` or `buckling` (or `thermal` and `thermal_stress`: [Thermal
simulation studies](#thermal-simulation-studies)), given by
`add_simulation_study` and changed by
`edit_simulation_study` (`"kind"`); its `eigen` settings (left out when
they are the defaults) say what it computes:

```json
{"cmd": "add_simulation_study", "name": "Vibration", "kind": "modal", "bodies": ["Body1"],
 "eigen": {"modes": 8}}
{"cmd": "edit_simulation_study", "name": "Vibration",
 "eigen": {"min_frequency": 100, "max_frequency": 2000, "load_case": "Preload"}}
{"cmd": "add_simulation_study", "name": "Column", "kind": "buckling", "bodies": ["Body1"],
 "supports": [{"name": "Foot", "faces": ["F1:side3"], "type": "fixed"}],
 "loads": [{"name": "Push", "faces": ["F1:side1"], "type": "force", "force": [-1000, 0, 0]}],
 "eigen": {"modes": 4}}
```

- `modes`: how many modes (modal; default 8) or load multipliers
  (buckling; default 4), 1 to 200.
- `min_frequency`, `max_frequency` (Hz, modal only): every mode in the
  range instead of a number of modes (`min_frequency` defaults to 0 and
  needs `max_frequency`); a range holding more than 200 modes is refused
  in words ("narrow the range").
- `load_case`: a modal study's prestress (the static state of that load
  case stiffens or softens the model: `K + K_G`; none: no prestress); a
  buckling study's load (none: its first load case, or every load when it
  has no cases). It must name one of the study's `load_cases`.

**Modal:** the generalised eigenproblem `K φ = ω² M φ` with the consistent
mass matrix, solved by shift-invert block Lanczos with the Sturm sequence
check (no mode below the last one found is missed). A modal study needs no
supports and no loads: a free body's rigid motions come out as modes of
about 0 Hz, marked `rigid` (only as many as the supports leave free: a
part that bounces on an elastic support without bending is not). Every body's material needs a density. A
prestressed study needs supports and loads; a prestress at or past the
model's buckling load, or a rotation at or past its critical speed, is
refused in words. A `rotation` in the prestress stiffens the model by its
stress and softens it across the axis (`− ω² M`); the frequencies are those
in the turning part's own frame, without the Coriolis force. **Buckling:** `(K + λ K_G) φ =
0` with the geometric stiffness of the load case's static state, in which
its pressures (a liquid's too) stay square to the walls as these move, so
do a prestress' pressures; a pressed area that ends at a free edge leaves
out that edge's part, which is not symmetric. The answer: the load
multipliers smallest in size and their shapes; a negative multiplier means
the model buckles under the load reversed (`reversed`). When all the ones
asked for are reversed, the lowest one in the direction of the loads up to
100 is added as one more mode; when there is none either, the answer has
`"no_multiplier_up_to": 100`. A body that yields before the lowest
multiplier in the direction of the loads is named in `yields_first`
(`{"body", "multiplier"}`, its yield strength over its largest von Mises
stress under the load case). It needs supports
and loads like a static study. In both, bonded contacts tie their bodies as
in a static study (the bodies bonded together have six rigid motions as
one, and one held only by its contact is held); contacts that open and
slide are refused. Both use the direct solver (a study forced
onto the iterative one is refused) and refuse a model whose factor, or
whose modes' strains and stresses, do not fit in memory (a frequency
range's once its modes are counted).

`simulation_check` of a modal study does not ask for supports or loads
unless it is prestressed (`a prestressed study needs supports`); a buckling
study's names them as a static study's does. Its `notes` say of a modal or
buckling study with a frictionless support that the modes that move across
it are not found (half a frame on its symmetry plane does not sway). The results key covers `kind`
and `eigen`.

The results: each mode is one of the results' cases, named `Mode 1`,
`Mode 2`, ... in ascending frequency (or size of the multiplier), so
`simulation_field` (`load_case: "Mode 2"`), probes and the VTK file show a
mode shape like a load case: its displacement scaled to a largest value of
1 mm (its largest component positive), its strains and stresses those of
that shape (relative values; no safety factor, no reactions). The answers
of `solve_simulation_study` and `simulation_results` add:

```json
{"analysis": "modal", "load_case": null,
 "total_mass": [3.14e-4, 3.14e-4, 3.14e-4, 5.2e-3, 4.19, 4.19],
 "centre_of_mass": [200, 5, 5],
 "units": {"length": "mm", "force": "N", "stress": "MPa", "frequency": "Hz", "mass": "t"},
 "modes": [{"name": "Mode 1", "frequency": 52.2, "eigenvalue": 107573.0, "rigid": false,
            "participation": [0.0, 0.0139, 0.0, 0.0, 0.0, 0.0],
            "effective_mass": [0.0, 1.93e-4, 0.0, 0.0, 0.0, 0.0],
            "mass_fraction": [0.0, 0.613, 0.0, 0.0, 0.0, 0.0]}]}
{"analysis": "buckling", "load_case": "Load case 1",
 "modes": [{"name": "Mode 1", "multiplier": 2.6987, "reversed": false}]}
```

`analysis` is `static` for a static, thermal or thermal stress
study's results. The participation
factors `Γ = φᵀ M r` are of the mass-normalised mode for the unit
translations along X, Y, Z and the unit rotations about X, Y, Z through
the centre of mass; the effective masses are `Γ²` (tonnes, and t·mm² for
the rotations), `mass_fraction` their shares of `total_mass` (the model's
mass and moments of inertia). The results file's format is version 3 (the
eigen section after the mesh's information). Tests: `core.fea`
(`core/fea/tests/solver/eigen_analysis.rs`: a cantilever's and a free–free beam's
frequencies against Euler–Bernoulli, a simply supported thick plate's modes
against the exact 3D solution, Euler's column, each within 1 % with a
convergence test; the rigid modes, the effective masses, a frequency range,
the prestress, the refusals), `core.model`
(`core/model/src/simulation/eigen.rs`).

## Simulation: contacts between bodies

Bonded contacts of a study of several bodies (the rows in
`core/model/src/simulation/contacts.rs`, the
detection in `document/simulation_contacts.rs`, the solver's ties in
`core/fea/src/contacts.rs`). Each body is meshed on its own; a contact joins
the meshes of two bodies where their faces touch.

```json
{"contacts": [{"name": "Contact1", "type": "bonded",
               "sides": [["F1:side2"], ["F4:end1", "F4:end2"]], "automatic": true},
              {"name": "Glue", "sides": [["F1:top"], ["F7:bottom"]],
               "suppressed": true, "tolerance": 0.5}],
 "auto_contacts": true}
```

- **A contact** (`contacts` of a study, left out when there are none):
  `name`, `type` (`bonded`, the default: the sides move together; the
  contacts that open and slide: "Simulation: sliding contacts, bolt
  preload"),
  `sides` (the faces of each side by their topological names; each side
  on one body), `automatic` (found by the detection; left out: added by
  hand), `suppressed` (kept as a row, not used in the solve), `tolerance`
  (mm; left out: the study's `contact_tolerance`). Names are unique in the
  study and both sides name faces; a face none of the study's bodies has
  is reported by `simulation_check` (`contact Glue: face F7:bottom is on
  none of the study's bodies`).
- **Found automatically** (`auto_contacts`, true when left out): when a
  study of two or more bodies is added, and when an edit changes its
  bodies or its `contact_tolerance`, the bodies' faces are triangulated
  (within a quarter of the tolerance, between 0.001 and 0.05 mm) and the
  faces of different bodies that lie within the tolerance of each other,
  straight across and facing each other, are found: one row per pair of
  bodies that touch, its sides the faces of each. Bodies that meet only
  along an edge or at a point are not in contact. A fresh detection keeps
  the rows added by hand; a pair that shares faces with an automatic row
  keeps that row's name, suppression and tolerance with the faces found
  now; a new pair gets a new row (`Contact<n>`); an automatic row found no
  more is dropped. `find_simulation_contacts` finds them again after the
  design changed.
- **In the solve** each contact that is not suppressed ties the finer side
  (the slave: its boundary triangles smaller on average) to the other by a
  mortar tie ("Simulation: mesh convergence, mortar
  tie" below): the slave faces within the tolerance of the master
  faces equal them in an integral sense. The ties are
  eliminated, not added as multipliers or penalties, so the system stays
  symmetric positive definite for both solvers and the constraints hold
  exactly (a uniform stress passes non-matching meshes exactly); a
  slave node a support holds in every direction stays the support's, one
  held in some directions follows its master in the others. Bodies held
  only through a contact with a held body pass the check against rigid
  motion; bonded bodies free together are named together (`body Root
  (bonded to Tip) can move along Y, …`). A contact whose faces do not lie
  within its tolerance is refused (`the faces of contact Glue do not touch
  within its tolerance`). A bar of two bonded bodies solves as one body
  (a verification case): exactly where the
  meshes match, within 1 % of the tip deflection where they do not (the
  finer half's own discretisation; the tie adds no error).

| Extends | Fields | Result |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | also `contacts` (the rows in the form above; each given replaces the study's) and `auto_contacts` | as above |

| Command | Fields | Result |
|---|---|---|
| `find_simulation_contacts` | `name` (the study) | `contacts`: the rows after the detection; undo step `Edit Bracket` (none when nothing changes) |

Tests: `core.fea` (`core/fea/tests/analysis/bonded.rs`: the touching faces
found and not those meeting along an edge, the tolerance, a bar in tension
exact on matching and non-matching meshes with both
solvers, a bar of two bonded bodies against
one body, a body held through its contact, the refusals, the tie points'
gaps and normals), `core.model`
(`core/model/src/simulation/contact_tests.rs`: the rows' file form and
checks, a detection merged into the rows, two bonded bodies solved as one,
a suppressed contact).

## Simulation: mesh convergence, mortar tie

Mesh convergence and the mortar tie
(`core/model/src/simulation/convergence.rs`,
`core/fea/src/mortar.rs`).

```json
{"cmd": "edit_simulation_study", "name": "Bracket",
 "convergence": {"refinement": "local", "watch": "max_von_mises",
                 "tolerance": 0.02, "max_solves": 5}}
```

- **Mesh convergence** (`convergence` of a static or thermal stress study,
  left out when off): `refinement` (`global`, the default: every size times 0.7 for each
  new mesh, the largest and smallest element, the local sizes, the arc an
  element spans on a curved face, the elements along the body's short edges
  and in thin tubes, and the growth between them; `local`: where the Zienkiewicz–Zhu
  estimate finds the error large, boxes around those elements with the
  sizes that halve the estimated error, kept for the meshes after),
  `watch` (`max_von_mises`, the default; `max_displacement`; `probe`: the
  von Mises stress at `probe`, a point in mm), `tolerance` (the watched
  value has settled when it changes less than this share between two
  solves; 0.02 when left out), `max_solves` (2 to 10, the first included;
  5 when left out). In a command `true` turns it on with its defaults (or
  the settings it had) and `false` turns it off. Refused in words: on a
  study that is neither (`Bracket: mesh convergence is for static and
  thermal stress studies`), a tolerance outside 0 to 100 %, a number of solves outside 2
  to 10, a probe without its point or a point without the probe. The
  setting is part of the results' key.
- **In the solve** the bodies are meshed and solved, meshed again finer
  from their surfaces and solved again until the watched value of every
  load case settles or the solves run out; a thermal stress study's
  temperatures are solved again on each mesh. With `global` a stress counts
  as settled only when the elements round its place did become smaller. The
  results are the last solve's; `simulation_results` (and the solve's
  answer) adds `convergence`: `refinement`, `watch`, `probe`, `tolerance`,
  `load_case` (the one that changed the most, whose values `steps` gives;
  null when the study has one), `converged`, `left` (about how much more
  still finer meshes would change the value, a share, by its last two
  changes; null when they do not tell), `stopped` (why no finer mesh could
  be made or solved, the results then being the last mesh's that was; else
  null), `rising` (the watched value kept rising in the last two refinements
  without its change shrinking: a stress singularity, a re-entrant corner
  or a point load, whose peak does not converge; read the results away
  from it) and `steps`, each solve's `nodes`, `elements`, `dofs`, `value`
  (MPa or mm), `change` (the share it changed from the solve before; null
  for the first), `refined` (the size of the elements round the value's
  place against theirs in the solve before; null for the first, a
  displacement and `local`) and `error` (the estimated relative error in
  the energy norm: of the energy of the whole mesh, not of a stress, and
  often a third to two thirds too low). The mesh's checks in `mesh` are the last mesh's. A study of
  bodies given already meshed cannot converge (`Bracket: mesh convergence
  needs the geometry of body Bracket to mesh it again`).
- **The mortar tie** of bonded contacts: the slave side equals the master
  side in an integral sense, `∫ ψ_j (u_s − u_m) dΓ = 0` for every slave
  node, with the dual basis `ψ` of the slave faces' quadratic shape
  functions (transformed so that every one integrates to a positive
  value), integrated exactly on the pieces each slave triangle and the
  master triangles projected into its plane cut each other into. Each
  slave node whose faces the master side covers (at least half of them)
  follows a sparse combination of master nodes, eliminated as before. A
  uniform stress passes non-matching meshes exactly (the patch test).
  Where the master side covers a slave triangle in part (a lap joint's
  edge between the mesh lines), `ψ` is dual on the covered part, so that a
  rotation passes too and the tie keeps the forces' moments.
- **Speed and Cancel on request** (criterion 3): `cargo test -p
  mitcad-model --release simulation::speed_tests -- --ignored --nocapture`
  meshes and solves a bar of about 150 000 unknowns and prints how long
  each took, and cancels a solve while it meshes, assembles, factorises
  and solves, each within a second. Not in every check.

| Extends | Fields | Result |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | also `convergence` (the settings above, `true` or `false`) | as above |
| `simulation_results`, `solve_simulation_study` | as before | also `convergence` when the study was solved with it |

Tests: `core.fea` (`tests/analysis/bonded.rs`: the bar in tension exact on
non-matching meshes, the two-body cantilever within 1 % of one body, a
finer side covered in part growing without stress and keeping the moment;
`mortar.rs`: the dual basis biorthogonal, the clipping), `core.model`
(`simulation/convergence_tests.rs`: the setting's file form and refusals,
a box meshed and refined everywhere and where the error is large until its
tip deflection settles, the history; `simulation/speed_tests.rs` on
request), `core.tetmesh` (`tests/mesher/verification.rs`: the
MacNeal–Harder straight and curved cantilevers refined as
`status.json`'s `converged.refine` lists, within 1 % on the finest mesh,
the error falling; the curved
cantilever, whose reference is a thin beam's theory, against the solid's
own converged value extrapolated from its meshes).

## Simulation: heat through contacts

Heat through contacts and the thermal units in inches (the
rows in `core/model/src/simulation/contacts.rs`, the heat conduction in
`core/fea/src/thermal.rs`).

- **Bonded contacts conduct heat.** In a thermal study (and in the heat
  conduction a thermal stress study solves for its temperatures) each
  contact that is not suppressed carries the heat between its bodies: a
  perfect contact (no `conductance`) holds its sides at one temperature,
  tied as the static analysis ties the displacements, so bodies bonded on
  matching meshes conduct as one body; a contact with a `conductance`
  (W/(m²·K), above 0) passes `h (T_s − T_m)` per area between its sides,
  the resistance `1/h` in series with the bodies'. A body bonded to one
  whose temperature is determined needs no fixed temperature, convection
  or radiation of its own. A thermal stress study whose temperatures come
  from a thermal study takes that study's contacts for its heat (their
  faces checked as the conditions' are: `the temperatures' study Heat:
  contact Glue: face F9:top is on none of the study's bodies`); the
  contacts and their conductances are part of its results key.

```json
{"contacts": [{"name": "Glue", "sides": [["F1:top"], ["F2:bottom"]], "conductance": 4000}]}
```

- **Check:** a `conductance` is only a thermal study's (`Expansion:
  contact Glue: only a thermal study's contact takes a contact
  conductance`) and positive (`Heat: contact Glue: its contact
  conductance must be positive`).
- **Radiation to surroundings at absolute zero** (space: `ambient`
  −273.15 °C) is accepted; below it is refused (`Heat: Glow: its ambient
  temperature must not be below absolute zero`). Newton's method starts at
  least at the temperature where the radiating faces give off the heat
  the fluxes and the heat generation bring in, so that surroundings at
  absolute zero do not start it where radiation's tangent vanishes.
- **Units:** the commands, queries and results stay in °C, W/m², W/m³,
  W/(m²·K), W/(m·K) and W; the Simulate workspace shows an inch design's values
  in °F, BTU/(h·ft²), BTU/(h·ft³), BTU/(h·ft²·°F), BTU/(h·ft·°F) and BTU/h
  (`app/COMMANDS.md`, the Simulate workspace's thermal units).

Tests: `core.fea` (`core/fea/tests/thermal/contacts.rs`: two bonded bodies
conducting as one on matching and non-matching meshes with both solvers,
two materials in series, a contact conductance's series resistance and
jump, a body determined through its contact, the refusals), `core.model`
(`core/model/src/simulation/thermal_tests.rs`: a thermal study of two
bonded bodies in W with and without a conductance, the conductance's
checks, the key), `core.tetmesh`
(`tests/mesher/verification.rs`: the modal, buckling and heat verification
cases, `tests/fieldcraft-cases/README.md`), `app.unit`
(`app/tests/simulation_units.cpp`: the thermal units and the results in
°F and BTU/(h·ft²)).

## Nonlinear simulation studies

Large displacements and plasticity
(the study's part in `core/model/src/simulation/nonlinear.rs`,
the solver in `mitcad-fea`'s `nonlinear.rs` and `plasticity.rs`). One more
`kind` of the studies above, `nonlinear`, with the same commands, queries,
results folder and undo: supports, loads, load cases, contacts, mesh and
solver as a static study's, and its `nonlinear` part:

```json
{"name": "Pull", "kind": "nonlinear", "bodies": [{"body": "F1.b0"}],
 "supports": [{"name": "End", "faces": ["F1:side3"], "type": "fixed"}],
 "loads": [{"name": "Tip", "faces": ["F1:side1"], "type": "force", "force": [0, 0, -50]}],
 "nonlinear": {"large_displacements": true, "steps": 10, "max_iterations": 25,
               "max_bisections": 8, "tolerance": 1e-6, "load_case": "Service",
               "plastic": [{"body": "F1.b0", "tangent_modulus": 2100},
                           {"body": "F4.b0", "yield_strength": 300, "tangent_modulus": 0},
                           {"body": "F7.b0", "curve": [[0.0012, 250], [0.01, 280], [0.05, 320]]}]}}
```

- **`nonlinear`** (left out when every value is its default):
  `large_displacements` (true when left out: the total Lagrangian
  formulation, large rotations, pressures that follow the deformed faces;
  false: small displacements and strains, plasticity only), `steps` (1 to
  100, default 10: equal load steps from nothing to the full load),
  `max_iterations` (1 to 200, default 25: Newton iterations a step may
  take), `max_bisections` (0 to 20, default 8: how many times a step that
  does not converge may be halved), `tolerance` (above 0 and below 1,
  default 1e-6: the out-of-balance forces over the forces acting at which
  a step has converged), `load_case` (the load case applied; left out: the
  study's first, or every load when it has no load cases).
- **`plastic`**: the bodies that yield (von Mises, isotropic hardening);
  the others stay elastic. Each names its `body` (uid, once) and either
  `tangent_modulus` (MPa, 0 or more: bilinear hardening, the slope of the
  stress–strain line past yield; 0 is perfectly plastic) with an optional
  `yield_strength` (MPa; left out: the material's `yield_strength`), or a
  `curve` of `[strain, stress]` points (MPa) of a tensile test from the
  yield point on, the strain logarithmic (a fraction, not percent) and the
  stress true: the stress may not fall, each point's strain must grow
  by more than its stress over Young's modulus, and past the last point
  the stress stays. With neither, the body takes its material's
  `stress_strain_curve` (see "Simulation studies: plasticity
  from the material" below).
- **The law** is read with the logarithmic strain when displacements are
  large, so a bar pulled to the stretch `l` carries `s A / l` and stops at
  its limit load or, when it hardens, at its largest force; with small
  displacements the section stays as it was and it carries `s A`.
- **The load** rises in proportion from nothing to its full value:
  forces, pressures, moments, gravity and the prescribed displacements of
  `displacement` supports alike. Each step is solved by Newton–Raphson
  iterations with the consistent tangent and a line search that shortens an
  iteration's step when it goes too far; a step that does not converge
  (its out-of-balance forces do not fall below the tolerance, an element
  turns inside out, the stiffness turns singular) is halved and tried
  again, and once two steps converge easily the step grows back (with
  plastic bodies, after more of them when the larger one has just failed).
  A step still not solved after `max_bisections` halvings stops the study: the
  steps solved so far are kept and `stopped` says in words how far the
  load was carried (`the load was carried only to 80 % of its full value:
  the step from 80 % to 82.5 % did not converge, even halved 3 times (the
  stiffness became singular: the structure may have collapsed, or a
  material yielded through)`; when the supports leave a body in a
  frictionless contact free to turn, it adds `a round part between
  frictionless contacts is free to roll: give the contacts a friction`). When not even the first step can be solved
  the solve is refused with that text.
- **Large displacements:** a pressure follows its faces as they turn
  and stretch; forces, moments, remote and bearing loads and gravity keep
  their directions and sizes. The point of a remote load and of a point
  mass goes with the faces that carry it, as on a rigid arm, so the lever
  is that of the moved part. A `pin` that holds radially and not
  tangentially lets the part turn: its faces stay round the axis. The
  other supports' directions stay those of the undeformed faces, a
  `frictionless` one's on a curved face too.
- **Results** (not in the design file; results format 4): each kept step
  is a case named `Step 1`, `Step 2`, … (the end of each of the `steps`
  equal steps, and the last state reached when the study stopped early)
  with the displacements, the total strain (Green–Lagrange with large
  displacements), the Cauchy stress and the reactions (their moments about
  the origin from the deformed places with large displacements), and the
  equivalent plastic strain of each step. On the surface of a body that has
  yielded the stresses, carried there from inside the elements, can read up to
  18 % over what its law allows. `simulation_results` answers
  `"analysis": "nonlinear"` and `nonlinear`: `large_displacements`,
  `load_case`, `plastic` (whether a body yields), `completed`, `stopped`
  (null or the text above), `steps` (`name`, `factor` 0 to 1, `iterations`,
  `max_plastic_strain` or null) and `history`, the convergence history:
  every load increment tried with `from`, `to`, `converged` and
  `residuals` (the relative out-of-balance force before each iteration's
  correction, the first before any; null where it grew without bound).
  With `at`, the `probe` also has `curve`: the load–displacement curve
  there, per step its `step`, `factor`, `displacement`, `magnitude` and
  `plastic_strain`. `simulation_field` takes `quantity`
  `plastic_strain` (no unit) and shows the last step unless `load_case`
  names another; with large displacements its automatic scale is 1 (the
  deformation as it is). The VTK file of `solve_simulation_study` is of
  the last step unless `load_case` names another.
- **Check** (`simulation_check`), besides a static study's entities: no
  supports, nothing that loads it (`the study has no loads and no
  prescribed displacement`), a plastic body whose hardening cannot be used
  (`body Body1: plasticity needs a yield strength: the material gives none
  and the study none either`, `body Body1: the tangent modulus of Steel
  must be 0 or more and below its Young's modulus`). A curve, the study's or
  the material's, whose first strain is 50 times the elastic strain of its
  stress or more is solved as it is and noted (`notes`): `body Body1: the
  strains of the stress–strain curve look like percent, as the first one is
  far beyond what its stress gives; give them as fractions (0.002 for
  0.2 %)`. `add_simulation_study`
  and `edit_simulation_study` refuse the settings out of range, a load
  case the study does not have, a plastic body that is not one of the
  study's or is listed twice, one with both a tangent modulus and a curve
  (`Bar: plastic body Body1 takes a tangent modulus or a stress–strain
  curve, not both`), a curve with a yield strength, and a yield strength
  without a tangent modulus.

| Extends | Fields | Result |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | also `kind` `nonlinear` and `nonlinear` (the object above; a given one replaces the study's) | as above |

The method, its limits and the verification: `core/fea/README.md`,
"Nonlinear analysis". Tests: `core.fea` (`core/fea/tests/nonlinear/`: a bar
past yield with bilinear hardening, small and large displacements, on two
meshes and two step sizes, against the bilinear law; a curve of two points
as the bilinear law; a cantilever's large tip rotation against the
elastica on every step, within 1 % at the full load, a coarser mesh
further off; a step halved until it converges; a load beyond the limit
stopping with its message; small displacements without plasticity as the
linear analysis; a pressure that turns with its face; the results file;
the return mapping's consistent tangent against differences in
`plasticity.rs`), `core.model` (`core/model/src/simulation/nonlinear_tests.rs`:
the file form, the checks in words, a bar solved past yield, the key), the
CLI test `cli.simulation_nonlinear_study` (a bar meshed and solved past
yield on the real kernel, its last step on the bilinear law, out of date
after an edit; a curve in percent noted), the UI tests
`ui-simulate-nonlinear`.

## Simulation: sliding contacts, bolt preload

Contacts that open and slide, and bolt preload (the rows
in `core/model/src/simulation/contacts.rs` and `bolts.rs`, a bolt's
resolution on the design in `document/simulation_bolts.rs`, the solver in
`core/fea/src/contact_analysis.rs` and `bolts.rs`). A static or thermal
stress study whose contacts include one that is not bonded, or that has a
bolt, is solved by the contact analysis.

```json
{"contacts": [{"name": "Contact1", "type": "friction", "friction": 0.15,
               "sides": [["F1:bottom"], ["F2:top"]], "automatic": true},
              {"name": "Seat", "type": "frictionless",
               "sides": [["F3:side1"], ["F1:hole1"]], "tolerance": 0.2}],
 "bolts": [{"name": "Bolt1", "bolt": "body", "body": "F3.b0",
            "preload": "force", "force": 12000},
           {"name": "Bolt2", "bolt": "connector",
            "ends": [["F4:side0"], ["F5:side0"]], "diameter": 8.2,
            "material": "steel", "preload": "shortening", "shortening": 0.05}],
 "solver": {"load_steps": 4}}
```

- **Contact types** (`type` of a contact row): `bonded` (the sides move
  together, as before), `separating` (the sides may open; while touching
  they do not slide), `frictionless` (they may open and slide freely),
  `friction` (they may open; while touching they stick until the
  tangential traction reaches `friction` times the pressure, Coulomb,
  then slide). A friction contact needs `friction` (not negative); the
  other types keep it unused. The detection (`find_simulation_contacts`,
  `auto_contacts`) finds the touching faces as before; new rows are
  bonded and a row found again keeps its type and coefficient. The
  contact's `tolerance` (the study's `contact_tolerance` when left out) is
  how far apart its faces may lie at the start and still come into
  contact. A contact that opens and slides belongs to a static, thermal
  stress or nonlinear study (`simulation_check` of another kind: `contact
  Seat: a contact that opens and slides belongs to a static, thermal stress
  or nonlinear study; make it bonded or suppress it`); a nonlinear study's
  are described in [Rubber in nonlinear
  studies](#rubber-in-nonlinear-studies).
- **A body touching itself**: a nonlinear study's contact takes
  `itself`, the uid of one of the study's bodies, in place of `sides`:
  `{"name": "Contact1", "type": "frictionless", "itself": "F1.b0"}`. Every
  outer face of the body is on both sides, as the body is when the study is
  solved, so faces that the design gets later count too; the body's every
  placement in the study. `sides` with the same faces twice is the same for a
  part of the body. Refused by the command: `itself` with faces in `sides`
  (`Press: contact Contact1 takes faces or a body that touches itself, not
  both`), a body the study does not have, and the type `bonded`.
  `find_simulation_contacts` neither finds nor changes such a contact.
  `simulation_check`: in a study of another kind `contact Contact1: a body
  touches itself only in a nonlinear study; suppress or delete the contact`,
  and without `large_displacements` `contact Contact1: a body that touches
  itself needs large displacements: turn on Large Displacements in Nonlinear
  Settings, or suppress the contact` (also for the same faces on both sides).
  `max_pressure`, `normal_force` and the areas are the whole contact's, not
  one side's half. Limit: faces that share a node with each other's element are
  never paired, so in a crease that folds shut the surface can pass into itself
  by a part of an element, without a pressure and without a part in
  `max_penetration`; smaller elements there narrow that strip.
- **Bolts** (`bolts` of a study, left out when there are none): `name`,
  `bolt` and its fields, `preload` and its value, `suppressed`.
  `bolt: "body"`: a bolt body of the study (`body`, its uid) and its
  pretension `section` (`origin` on the plane, `direction` along the
  shank); left out, the section is the middle of the body's longest outer
  cylindrical face (its shank), across its axis (a body without one:
  `bolt Bolt1: its body has no round shank to place the pretension section
  on; give the section`). The section must cross the free shank: one
  through nodes a support holds along the shank, or a bonded contact, is
  refused. `bolt: "connector"`: a bolt between two holes with no
  modelled bolt: `ends` (the faces of each end by their topological names).
  A hole's wall stands for the head or the nut over it: the force presses
  the ring of the part's flat face around the hole's outer end that a head
  1.5 diameters across covers, and the bolt reaches from the one ring to
  the other; one hole cut through every part has one name and is given at
  both ends. In a countersink the head presses on the countersink, two
  diameters across at most, and where a hole comes out on a round or
  slanted face on that face under the head; where those are too steep, the
  bolt is refused (`…; pick the face under the head or the nut instead of
  the hole's wall`). A blind hole takes the force on its wall. The
  mesh is finer round the hole's open ends (two elements across the ring), and on
  picked faces no larger than a washer, unless the study gives those faces a
  local size. Other faces are pressed evenly all over, the
  bolt reaching from their middle: `simulation_check` notes flat faces of a
  larger area than a washer three diameters across (`bolt Bolt1 presses
  evenly on a whole face much larger than its head, …; pick its hole's wall
  instead`), and two connectors with an end on the same faces are refused
  (both would act in their middle). Then
  `diameter` (the stressed diameter, mm) and `material` (a material id of
  the design, its Young's modulus needed, in a thermal stress study its
  thermal expansion too; left out: steel, 210000 MPa and 12e-6 per °C,
  whatever the bolted parts are made of). In a thermal stress study a
  connector grows by `α (T − T_ref) L` in every load case, T the mean of its
  two ends, so a joint of one material warmed evenly keeps its preload. The preload: `"preload": "force"` with `force`
  (the bolt's tension after the preload, N) or `"preload": "shortening"`
  with `shortening` (across the section, or of the connector's free
  length, mm). A study with a bolt needs no load: the preload loads it.
- **Steps.** With bolts, the results' first case is `Preload` (the bolts'
  preloads alone, no load, the supports' prescribed values held at 0);
  every load case then starts from it with the bolts locked (a bolt
  body's shortening kept, a connector acting as a bar of stiffness
  `E A / L` from the length it reached). A load case of the study's own
  named `Preload` is refused beside bolts. Each case is applied in load
  steps (`solver.load_steps`, 1 to 1000; left out: 1 without a separating
  or friction contact, 4 with one), each solved by Newton's iterations.
- **In the solve** (recorded choices): surface to surface, mortar-type:
  the slave side's (the finer) integration points projected onto the
  master side's quadratic triangles, the gap and the sliding weighed by
  each slave corner's linear function: one contact point per slave
  corner, the pressure linear between them (exact for a uniform
  pressure); augmented Lagrange: the pressures and the tangential
  tractions refined until the penetration is below a ten-millionth of the
  model's size, so the result does not depend on the penalty; small
  sliding: the pairing and the normals kept through the analysis.
  Initial gaps close and small interferences open by the same equations.
  A body held only by contacts is kept by weak springs while they close;
  without them, one its contacts do not hold is refused (`a body held only
  by its contacts is free to move: …; add a support, or a separating or
  friction contact`). A bolt body's section doubles the nodes it crosses
  (the results' mesh has them twice).
- **Results** (`simulation_results`, `solve_simulation_study`): each case
  of a study with contacts that open and slide or bolts adds `contacts`
  (per contact that is not bonded: `normal_force` and `friction_force` in
  N, `max_pressure` in MPa, `max_penetration` in mm, `touching_area` and
  `sliding_area` in mm²), `bolts` (per bolt: `force`, its tension in N,
  `shortening` in mm, and of a connector `length`, the free length in mm its
  stiffness `E A / L` was calculated with, and `material` by name), `load_steps` and `contact_iterations`.
  `simulation_field` takes `contact_pressure` (MPa), `contact_gap` (mm,
  negative: overlap), `contact_sliding` (mm, how far the sides moved along
  each other) and `contact_status` (0 open, 1 sticking, 2 sliding) at the
  contact sides' nodes (0 elsewhere), on the deformed shape. The results
  file (`mitcad-fea`'s, version 5) keeps them; the results key follows the
  bolts' sections found and their moduli.

| Extends | Fields | Result |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | also `bolts` (the rows in the form above; each given replaces the study's), a contact's `type` and `friction`, `solver.load_steps` | as above |
| `simulation_results` | as before | each case also `contacts`, `bolts`, `load_steps`, `contact_iterations` |
| `simulation_field` | `quantity` also `contact_pressure`, `contact_gap`, `contact_sliding`, `contact_status` | as before, `unit` MPa, mm or none |

Tests: `core.fea` (`core/fea/tests/contact`: Hertz's cylinder on a plane,
the pressure at the touching point and the inner half's mean within 3 % on
the fine mesh, its width closer to b than on a coarse one; a block sliding
with friction needing μ N on two meshes, one
pushed too little sticking, frictionless and separating contacts; a
bolted joint's preload against `k_b / (k_b + k_j)` with a bolt body and
with a connector, by force and by shortening, opening past the separation
load, exact on two meshes; the refusals; the results file and the contact
field), `core.model` (`core/model/src/simulation/bolt_tests.rs`: the
rows' file form and checks, a detection keeping a row's type, the key
following a bolt's resolution, a bolted joint solved through a study).

## Simulation: bolts found on the design

Bolts found on the design (the finding in
`core/model/src/document/simulation_bolt_finder.rs`, the sizes, the
proposed preload, the section's place and the merging in
`core/model/src/simulation/bolt_finder.rs`). `find_simulation_bolts`
proposes a bolt body for each study body that is a bolt and passes through
two of the study's other bodies; the user keeps, edits or suppresses each
as a contact found by `find_simulation_contacts`.

```json
{"cmd": "find_simulation_bolts", "name": "Joint"}
→ {"bolts": [{"name": "Bolt1", "bolt": "body", "body": "F4.b0",
              "section": {"origin": [0, 0, -4], "direction": [0, 0, 1]},
              "preload": "force", "force": 6354, "automatic": true,
              "nominal": {"source": "library", "designation": "M5x20",
                          "diameter": 5, "length": 20, "pitch": 0.8}}]}
```

- **What is a bolt.** A study body that is either
  - an inserted library fastener (a component from a library, linked or
    copied, or a BUILD part) whose size names a nominal diameter and
    length: the first word `M<d>x<l>` (or `M<d>x<pitch>x<l>`) of its row
    or designation (`M5x20`, `M10x20 DIN 933`, `ISO 4762 M5x16`); its
    pitch the size's, or the ISO coarse pitch of the diameter; its shank
    the longest outer cylindrical face of the nominal diameter (within 2 %). A nut's
    or a washer's size (`M5`) names no length: they are clamped parts,
    never bolts; or
  - a body with a modelled external thread (a `thread` feature with
    `modeled`, at the marker, that worked): its size the thread's (a
    custom thread's of its values), in a body scaled after it [the one it has
    there](core.md#the-thread-of-a-body-scaled-after-it), its shank the
    threaded face as it was before the thread, moved and scaled with the body
    since. The thread may have been cut on another body that a `combine` or
    another feature joined to this one since (a threaded shank joined to its
    head), a tool of another component then where the join read it, or the
    body or the shank may be a copy (a pattern's, a mirror's, a copying
    `move`'s, a `derive`'s): the shank has the moves and scales of each body
    while it was on it. Of a body with several threads, the first whose
    shank passes through two bodies makes the bolt. A body that a threaded
    shank was cut out of is none. A cosmetic
    thread alone makes no bolt.
  A library fastener is taken before a thread on the same body.
- **Through two bodies.** The shank must pass through holes of at least
  two other study bodies: the parts it clamps, a nut or a tapped body
  among them. A body surrounds the shank where four lines parallel to the
  bolt's axis, 1.4 shank radii off it on either side, all run inside it
  while the axis itself does not, over at least a twentieth of the
  diameter along the shank. A clearance hole up to 1.2 d across, a tapped
  hole and a nut's hole are all seen so; the part of a counterbore wider
  than the lines is not. The same lines on the bolt find its head (where
  it is wider than its shank); a body where the head is overlaps the bolt
  and is not clamped there.
- **The section** (`section` of the bolt, given): across the shank, in the
  middle of the clamped body nearest the head (the part under the head,
  away from the nut or the tapped body), its `direction` along the axis
  toward the head; a bolt without a head (a stud) in the middle of
  everything it passes through.
- **The proposed preload** (`"preload": "force"`): 70 % of the yield
  strength of a property class 8.8 bolt (640 MPa, ISO 898-1) over its
  tensile stress area `π/4 (d − 0.938194 P)²`, to the newton (M5: 6354 N,
  M8: 16401 N). It is a starting value: give the bolt's own class and
  tightening.
- **The rows.** A found bolt has `automatic: true` and its `nominal` size:
  `source` (`library` or `thread`), `designation` (a library fastener's
  `M5x20`, a thread's own, `M8x1.25`), `diameter` and `pitch` (mm), a
  library fastener's `length` (mm). A fresh finding updates an automatic
  bolt on the same body (its section and size; its name, preload and
  suppression stay) and drops one found no more; bolts added by hand stay,
  and a body that has one is not proposed again. New bolts are named
  `Bolt<n>`. `add_simulation_study` and `edit_simulation_study` take
  `automatic` and `nominal` in the rows as they are given back; a
  `nominal` without a positive diameter or pitch, or with a length that is
  not positive, is refused (`Joint: bolt Bolt1: its nominal size needs a
  positive diameter and pitch`).
- **Not done here.** The bodies are taken as the study meshes them,
  placed in the design by their occurrences ([Simulation: bodies in
  their occurrences](#simulation-bodies-in-their-occurrences)):
  a library fastener is found where it is inserted. The contacts are
  left as they are: the touching faces under the head and between the
  plates are bonded when found; make them separating or friction for the
  preload to clamp.

| Command | Fields | Result |
|---|---|---|
| `find_simulation_bolts` | `name` (the study) | `bolts`: the study's bolts after the finding; undo step `Edit Joint` (none when nothing changes) |

| Extends | Fields | Result |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | a bolt row also `automatic` and `nominal` | as before |

Tests: `core.model` (`core/model/src/simulation/bolt_finder_tests.rs`: a
library item's size read, the proposed preload, the pieces along an axis
and the section's place, a fresh finding keeping bolts added by hand and
a found bolt's edits, the rows' file form and check),
`cli.simulation_bolts_thread` (`tools/cli/tests/simulation_bolts_thread.json`:
a bolt body with a modelled M8 thread through two plates with a clearance
hole and a third plate beside them, one bolt found with its section in the
upper plate's middle and its preload 16401 N; its name and preload kept
when found again; none through one plate; found again where the bolt and
the plates were moved to and scaled after the thread, there as an M16; a
shank threaded as a body of its own, moved under its head, joined to it and
scaled, found as an M12 on the head's body), `core.model.joints`
(`core/model-tests/joints/src/joined_bolts_7252_tests.rs`: that shank and
its copy, either body scaled before the join, a shank of another component,
a leg that a pattern built again, and a pin that a shank was cut out of), and
the UI test `tools/ui-simulate-bolts-test.sh` (an ISO 4762 M5x20 of a
fastener library made by the generator, through two plates: New Study,
Find Bolts, the bolt kept by its panel, suppressed and back on Undo).

## Simulation: plasticity and tensile strength

A stress–strain curve from the material, the tensile strength and plastic
bodies in the Browser, for [Nonlinear simulation studies](#nonlinear-simulation-studies). The
materials' `tensile_strength` and `stress_strain_curve` are those of
"Material properties"; the study's part in
`core/model/src/simulation/nonlinear.rs`.

- **A plastic body's law comes from its material by default.** An entry of
  a nonlinear study's `plastic` list with only its `body` (neither
  `tangent_modulus` nor `curve`) hardens along its material's
  `stress_strain_curve` (the material the study gives the body, else the
  body's own), the same `[strain, true stress in MPa]` form from the yield
  point on. The study's own values stay as an override: a `curve` of the
  study's replaces the material's, and a `tangent_modulus` makes the
  hardening bilinear from the study's `yield_strength`, else the
  material's. A `yield_strength` without a `tangent_modulus` is refused
  (`Bar: plastic body Body1: a yield strength of its own goes with a
  tangent modulus; without one it takes its material's stress–strain
  curve`): a curve starts at its own yield point.

  ```json
  {"cmd": "edit_simulation_study", "name": "Pull",
   "nonlinear": {"steps": 4, "plastic": [{"body": "F1.b0"}]}}
  ```
- **No law:** a plastic body whose study gives no law and whose material
  has no curve is a problem of `simulation_check` (`body Body1: plasticity
  needs a stress–strain curve or a tangent modulus: the material gives no
  stress–strain curve and the study neither`), as is a material curve the
  analysis refuses (`body Body1: the stress–strain curve of Steel must
  have its points past yield in order of growing plastic strain (…)`).
- **The results follow the material's curve:** the study's results key
  takes the curve its plastic bodies read, so a change of the material's
  curve makes the results out of date (`current: false`) as any change of
  the study does.
- **`simulation_studies`** answers per nonlinear study with plastic bodies
  also `plastic_bodies`, the Browser's rows under the study: per plastic
  body (in the order of `plastic`; one the study does not have is left
  out) its `body`, `name`, `law` (`bilinear`, `curve`, or `none` when
  neither the study nor the material gives one), `from_material` (the
  material's curve, or a bilinear law's yield strength) and, when the law
  cannot be used, `problem` in words (the texts above, without the body's
  name).
- **Tensile strength with the results:** `simulation_results` and
  `solve_simulation_study` answer per case (not for a modal or buckling
  study's mode shapes, whose stresses are relative) `max_von_mises`'s
  `tensile_strength` (MPa: that of the material of the body the largest
  von Mises stress is in; null when it gives none) and
  `min_tensile_factor` (`value` and `at`: the lowest tensile strength over
  the averaged von Mises stress, over the bodies whose material gives a
  tensile strength, as `min_safety_factor` is the yield strength's; null
  when none does).

Tests: `core.model` (`core/model/src/simulation/nonlinear_tests.rs`: a
plastic body's law from its material, the study's own winning, no law in
words, a material curve the analysis refuses, a bar solved along its
material's curve against the curve's law, the curve in the key), the CLI
test `cli.simulation_nonlinear_study` (on the real kernel: the bar along
its material's curve, its tensile strength against the largest stress,
the `plastic_bodies` rows, a material without a curve as a problem).

## Simulation: Show Mesh and the report

The views and the report of a solved study
(`core/model-api/src/simulation.rs`,
`core/model-api/src/simulation_report.rs`, the elements' quality in
`core/fea/src/quality.rs`).

```json
{"query": "simulation_report", "study": "Bracket", "units": "inch",
 "probes": [[50, 5, 5]], "pictures": [{"title": "Von Mises stress", "src": "data:image/png;base64,..."}]}
```

- **Show Mesh** (`simulation_mesh`): the outside of the session's mesh of
  the study, each boundary face of an element as four flat triangles of
  its own valued by the element's **radius ratio** (three times the
  inscribed sphere's radius over the circumscribed one's: 1 for a regular
  tetrahedron, near 0 for a flat one), undeformed, in the form
  `simulation_field` answers (`points`, `values`, `triangles`, `min`,
  `max`; `quantity` `element_quality`, no unit), with `edges` (the element
  edges on the outside, corner to mid-edge node to corner, two point
  indices each, every edge once), `worst` (the `worst` elements of the
  lowest radius ratio, 10 when left out, at most 100, worst first: `body`,
  `radius_ratio`, `min_dihedral` and `max_dihedral`, the interior angles
  between its faces in degrees, and `at`, its corners' middle in mm) and
  `mesh` (as `simulation_results` gives it, each body's checks after
  meshing). `solved: false` without results in the session; `current` as
  `simulation_results`'.
- **Markers:** `simulation_field` also answers `min_at` and `max_at`, the
  places of the lowest and the highest value among its points as they are
  drawn (moved by the scale; null without points): the results view marks
  them.
- **The report** (`simulation_report`): one HTML page with its style
  inside (`html`) and its `title` (`Bracket: simulation report`): the
  analysis and the units; the set-up (each body's material with its
  Young's modulus, Poisson's ratio, yield strength, density, a thermal
  study's conductivity and expansion and the values' source, `not given`
  for a value the material lacks; the supports, loads and thermal
  conditions with their type, what they are applied to as counts — `2
  faces`, `every body` for gravity, never the entities' names — and their
  values with units; a thermal stress study's temperatures and strain-free
  temperature; the bodies counted as beams and shells, with the thickness;
  the bolts with their preload; a nonlinear study's displacements (large or
  small) and plastic bodies with their law; a print strength study's print
  settings with where each comes from; the load cases with their factors and
  the one a modal, buckling or nonlinear study is of; the contacts with their
  friction or conductance and the contact tolerance; the mesh and solver settings with the local sizes
  and the mesh convergence); with results the mesh (nodes, elements, the
  solver's unknowns, per body its element size, volume against the body's,
  node distance, dihedral angles, radius ratios, slivers and faces left
  out), the results (per load case the largest displacement and von Mises
  stress with their places, the lowest safety factor and each support's
  reaction force and moment; a modal or buckling study's modes with their
  frequencies or load multipliers; a thermal study's temperatures, heat
  flux and heat per condition; a nonlinear study's steps), the mesh
  convergence history, the `probes` (points in mm: per load case the
  displacement's size and the von Mises stress there, or `outside the
  bodies`) and the `pictures` (each `title` and `src`, an image URL the
  caller gives: a data URL, or a name its viewer resolves) at the end.
  `units`: `metric` (mm, N, MPa, N·mm, mm/s², g/cm³; the default) or
  `inch` (in, lbf, psi, lbf·in, in/s², lb/in³); temperatures in °C and the
  heat results in the model's units in both; a thermal condition's flux,
  heat generation and coefficient in BTU, h, ft and °F in an inch report, as
  its panel takes them. A study without results in
  the session gets its set-up alone and says it has not been solved; one
  whose results are of another design says they are out of date.
- **`solve_simulation_study` with `report`** writes the report of the
  results it answers (metric) to that HTML file after the solve and
  answers `report`; `mitcad-cli simulate <design> <study> --report
  <file.html>` does it headless.

| Extends | Fields | Result |
|---|---|---|
| `solve_simulation_study` | also `report` (an HTML file) | also `report`: the file written |

| Query | Fields | Result |
|---|---|---|
| `simulation_mesh` | `study`, `worst` (how many of the worst elements, 10 when left out, at most 100) | `study`, `solved`, `current`, `quantity` (`element_quality`), `unit`, `scale` (0), `min`, `max`, `points`, `values`, `triangles`, `edges`, `worst`, `mesh` |
| `simulation_report` | `study`, `units` (`metric` or `inch`), `probes` (points, mm), `pictures` (`{title, src}`) | `study`, `solved`, `current`, `title`, `html` |

| Extends | Fields | Result |
|---|---|---|
| `simulation_field` | as before | also `min_at`, `max_at` |

Tests: `core.fea` (`core/fea/src/quality.rs`: a regular tetrahedron's
radius ratio 1 and dihedral angles 70.5°, a corner tetrahedron's right
angles, a sliver found worst, the outside with each face and edge once),
`core.model.api` (`simulation_report.rs`: the page of a solved static
study with its set-up, mesh, results, reactions and convergence history,
an unsolved and an out-of-date one, an inch report's values, probes and
pictures, a modal study's modes; `simulation.rs`: the extremes' places),
`cli.simulation_views` (`tools/cli/tests/simulation_views.json`: Show
Mesh and the report on a solved cantilever, out of date after an edit),
`cli.simulate_report` (`tools/cli/simulate-report-test.cmake`: the saved
cantilever of `cli.simulation_study` solved by `mitcad-cli simulate
--report`, its page read), `cli.simulate_owner_design`
(`tools/cli/simulate-owner-design-test.cmake` with
`tools/cli/tests/opened-design/simulation_owner_design.json`: one of the
owner's designs of `MITCAD_DESIGN_CORPUS`, found by its content id and
copied, a static study of one of its bodies set up, meshed, solved, its
results, mesh and report read; then the saved study given to
`mitcad-cli simulate --report`
with the same results folder, which takes the kept results as current
without solving again: every face meshed, the volume within 1 %, the
support carrying the load within 1 %, the report's sections; skipped
without the design).

## Topology studies

Topology optimisation (the study's
part in `core/model/src/simulation/topology.rs`, Make Body in
`core/model/src/document/simulation_topology.rs`, the optimiser in
`mitcad-fea`'s `topology/`). One more `kind` of the studies above,
`topology`, called **Topology Optimization** in the app (its tab is
**Topology**), with the same commands, queries, results folder and undo: the
study's bodies are the design space; its supports, loads, load cases,
materials and mesh are a static study's; its `topology` part says how
much material the result keeps and how it may be made. The result is the
material that carries the loads most stiffly (minimum compliance, the
loads' work, summed over the load cases) with the target share of the
design space's volume.

```json
{"name": "Arm", "kind": "topology", "bodies": [{"body": "F1.b0"}],
 "supports": [{"name": "Wall", "faces": ["F1:side3"], "type": "fixed"}],
 "loads": [{"name": "Tip", "faces": ["F1:side1"], "type": "force", "force": [0, 0, -500]}],
 "topology": {"volume_fraction": 0.35, "voxel_size": 2, "filter_radius": 3,
              "keep_offset": 2, "keep_faces": ["F1:top"], "keep_bodies": ["F4.b0"],
              "obstacles": ["F9.b0"], "symmetry": [{"axis": "y", "at": 10}],
              "extrusion": "z", "milling": "-z", "overhang": {"build": "z", "angle": 45},
              "max_iterations": 200, "tolerance": 0.01, "threshold": 0.5,
              "smoothing": 10, "verify": true, "min_safety_factor": 2}}
```

- **`topology`** (left out when every value is its default):
  `volume_fraction` (above 0 and below 1, default 0.3: the share of the
  design space's volume the result keeps, the kept regions included) or
  `target` `lightest` ("Simulation: the lightest shape and
  print" below), or
  `mass` (kg: the share from the first body's material's density and the
  volume of the design space's voxels, obstacles taken out; refused when it
  is not less than the design space weighs); `voxel_size` (mm; left out: the
  design space's box in about 60 000 voxels, a whole number of them across
  its thinnest side, or across the longer part of it beside a symmetry
  plane; a given size is kept, and a side that is not a whole number of
  voxels is then thicker or thinner on them, see `design_space`; bodies the
  voxels would join though no bonded contact does are refused: `Lower and
  Upper have no bonded contact, but voxels of 1.5 mm would join them into
  one piece: …`); `filter_radius` (mm; left out: 1.5 voxels: the
  thinnest members come out about as thick, some down to half of it: no
  limit on the member size is held); `keep_offset` (mm, 0 or more; left
  out: 0: the voxels the faces of the supports and loads pass through are
  kept, and those within this offset beyond them; a frictionless support's faces, most often a symmetry
  plane's, are not kept), `keep_faces` (more faces kept, by their
  topological names), `keep_bodies` (study bodies kept whole, by uid, or
  `{"body", "occurrence"}` for one placement only),
  `obstacles` (bodies of the design whose volume stays empty, by uid or
  `{"body", "occurrence"}`, each where its occurrence places it; not a
  placement the study analyses; a kept region wins over an obstacle); the
  manufacturing constraints `symmetry` (planes across `x`, `y` or `z` at
  the coordinate `at`, one per axis, cutting the design space),
  `extrusion` (`x`, `y`, `z` or any direction as a vector `[x, y, z]`:
  the result is the same along it), `milling` (`x`, `-x`, … `-z` or a
  vector: the direction a tool moves into the part; every void opens
  towards the tool, so the density only grows along it; with
  `two_sided_milling` the tool also comes from the other side) and
  `overhang` (3D printing: `build`, the build direction by name or as a
  vector, and `angle`, 0° to 90° exclusive, default 45°: the smallest
  angle from the build plate an overhang may have; every voxel rests on
  the voxels of the layer below it within that cone, so built along an axis
  36° to 45° holds 45° and over 45° only vertical walls are made, see
  `overhang` in the results; kept voxels may overhang). Constraints that
  undo each other are problems in `simulation_check` and when solving:
  `symmetry` across an axis the `milling` has a part along (but along the
  axis itself with `two_sided_milling`) or the `build` direction has a part
  along, and `milling` not along the `build` direction;
  `max_iterations` (1 to 2000, default 200), `tolerance` (default 0.01: the largest change of a density at which the
  design is done); `threshold` (above 0 and below 1, default 0.5: the
  density at which the shape's surface lies), `smoothing` (0 to 200,
  default 10 steps), `verify` (default true: the shape checked by a static
  analysis), `min_safety_factor` (a stress constraint during the
  optimisation: the design's stresses held under the
  material's yield strength over it, by the method of moving asymptotes;
  the checked shape's results say whether it holds there; see "Topology
  studies: directions, milling and safety" above).
- **The method** (`core/fea/README.md`, "Topology optimisation"): a
  structured voxel grid over the design space's box (placed symmetric about
  the symmetry planes), SIMP (penalty 3, void voxels at 10⁻⁹ of the
  material's modulus) with a density filter and Heaviside projection (β
  from 1 to 16), updated by the optimality criteria method (`update`
  `optimality_criteria` in the results; with a minimum safety factor the
  method of moving asymptotes, `mma`; `converged` when the design no
  longer changes or its compliance has settled at β 16), every load case solved matrix-free
  by multigrid-preconditioned conjugate gradients started from the
  previous iteration. The loads and supports are those of the bodies'
  tet10 mesh carried to the voxels; a topology study takes no gravity (its
  weight changes with its shape) and no displacement other than 0.
- **The shape:** the densities' iso-surface at `threshold` of the load
  path only (material above the threshold that no chain of such voxels,
  joined by their faces, links to a supported voxel floats and is left
  out), smoothed, as a
  closed triangle surface, its triangles coarsened within a twentieth of a
  voxel (Decimate's edge collapses: the iso-surface's many triangles far
  smaller than a voxel go). After the optimisation the solve checks it
  (`verify`): the shape is meshed by the analysis mesher (elements of one
  to one and a half voxels, no refinement by the facets' angles), each of its facets
  belongs to the bodies' face nearest to it (within one and a half voxels,
  facing the same way) and takes that face's supports and loads (a frictionless
  support holds along the original face's normal, not along the rounded
  rim's own; a force on faces, and a pressure that pushes one way, keep their
  force and act through the original faces' centre, whichever facets carry
  them; a pressure that pushes several ways, as in a hole, keeps the force it
  has on the original faces), and it is solved as a linear static study; its compliance is compared with the voxels' of
  the same design cut at `threshold` (`check.voxel_compliance`; the grey
  design the optimisation ended on is `topology.compliance`). A
  support or load on edges or vertices does not carry onto the shape: the
  check then says so and the optimisation's results stay.
- **Progress and stopping:** the solve's stage is `optimise` with the
  share of `max_iterations` done; the prepared solve's progress
  (`mitcad-cli`, the app) has `topology`: `iteration`, `compliance` (every
  iteration's), `volume_fraction`, `change`, `beta`; its shape so far comes
  from the prepared solve's `topology_shape` (`{"iteration", "points",
  "triangles", "volume", "dropped"}`). Cancelling during the optimisation
  keeps the last design analysed (`status` `stopped`), usable like any
  other; Solve optimises such a study again.
- **Results** (not in the design file; results format 8):
  `simulation_results` answers `"analysis": "topology"` and `topology`:
  `status` (`converged`, `iteration_limit`, `stopped`), `update`
  (`optimality_criteria`, or `mma` with a minimum safety factor),
  `penalty`, `iterations`, `compliance` (N·mm), `volume_fraction`,
  `target`, `design_volume` (mm³, of the voxels, obstacles taken out),
  `design_space` (`volume`: the bodies' mm³, `voxel_volume`: their voxels';
  the app warns, as of the rest here and with every target, `lightest` too,
  when they are more than 2 % apart, since the shape is then thicker or
  thinner than the bodies; `filled_faces`: how many of the bodies'
  faces are walls of holes or gaps thinner than a voxel, which the shape
  fills, and the app says so; `wall`: the flat wall across an axis whose
  thickness the voxels round the most, `thickness` and `on_voxels` (mm; 0: no
  voxel is in it), when that is more than 5 % off, else null; the app names
  it; null in results of an earlier
  version), `overhang` (`asked` and `held`, degrees: the flattest overhang
  the voxels allow for the angle asked; the app warns when they differ;
  null without the constraint), `grid` (`origin`, `size`, `cells`),
  `voxels` (`design`, `kept`, `empty`), `history` (per iteration
  `compliance`, `volume_fraction`, `change`, `beta`, `solver_iterations`,
  `stress`: the design voxels' largest von Mises stress, MPa),
  `check` (null without the check; else `compliance`, `voxel_compliance`,
  `difference` (body over voxels, minus 1) and `volume`, or `error` in
  words), `min_safety_factor` (the lowest yield strength of the study's
  bodies over the checked shape's largest von Mises stress; null without the
  check or when a body's material gives none), `stress_limit`
  (the stress the optimisation held the design under, MPa; null without a
  minimum safety factor). Its `cases`
  are the check's static results on the shape's mesh (body `Arm shape`),
  so `simulation_field`, probes and the VTK file show the shape's stresses.
  The results key also follows the obstacles' shapes.
- **Check** (`simulation_check`), besides a static study's entities and
  the kept faces: no supports, no loads, gravity (`load Weight: a topology
  optimization takes no gravity, as its weight changes with its shape`), a
  displacement other than 0, mesh convergence, bodies of different
  materials, an obstacle that is gone. `add_simulation_study` and
  `edit_simulation_study` refuse values out of range (`Arm: the volume
  fraction must be between 0 and 1`), two symmetry planes across one axis,
  a kept body that is not the study's, an obstacle that is.

| Extends | Fields | Result |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | also `kind` `topology` and `topology` (the object above; a given one replaces the study's) | as above |

| Command | Fields | Result |
|---|---|---|
| `make_simulation_topology_body` | `name` (the study), `threshold`, `smoothing` (the study's when left out) | `mesh_feature`, `feature`, `body`, `body_name`, `triangles`, `volume`, `dropped`; undo step `Make Body from Arm` |

| Query | Fields | Answer |
|---|---|---|
| `simulation_topology_shape` | `study`, `threshold`, `smoothing` (the study's when left out) | `{"solved": false}` before a solve; else `current`, `threshold`, `points` and `triangles` (flat lists, counter-clockwise from outside), `volume` (mm³), `dropped` (pieces smaller than eight voxels left out) |

`make_simulation_topology_body` takes the study's current results' shape,
adds it as a mesh body (a base feature `Arm Shape`, body `Arm Mesh`) and
converts it to a solid with Convert Mesh's Faceted solid
(feature `Arm Body`, vertices welded within a thousandth of a voxel), which
hides the mesh body; both in one undo step. Refused in words without
current results, with no material above the threshold, or when the
conversion fails; then, and when it is cancelled, the design, Undo and Redo
are as before the command.

Tests: `core.fea` (`core/fea/src/topology/tests.rs`: the voxel element
without rigid-motion work, the multigrid solver against a direct solve
with supports in any direction, the densities' sensitivities through the
filter, projection, symmetry, extrusion, milling and overhang against
differences, the voxels inside a surface, the grid's placement, a ball's
closed iso-surface, stopping, convergence; `core/fea/tests/topology/`: the
MBB beam against the papers' compliance and chords, the cantilever
symmetric and stiffer than a beam of more volume, the voxel analysis of a
solid bent bar against a fine tet10 mesh with the error falling as the
voxels shrink, the
manufacturing constraints, an obstacle and a kept face, the refusals, the
results file), `core.model` (`core/model/src/simulation/topology_tests.rs`:
the file form, the checks in words, a cantilever optimised and its shape
checked, a stop keeping its design, the job's live design, the key), the UI
tests `ui-simulate-topology` (a block optimised on the real kernel, its shape
checked and made a body).

## Simulation: beams, shells and mixed models

Beams, shells and mixed models (`core/model/src/simulation/structural.rs`,
the solver's `beam`, `shell`, `section` and `structure` modules in
`core/fea`). A static study may model some of its bodies as **beams** or
**shells** instead of solids; they are solved with its solid bodies as one
mixed model.

- **File form:** the study's `idealisations`, each `{"body": "F1.b0", "as":
  "beam"}` with `pinned` (its ends' bending moments released where it
  meets other members; false by default) and `elements` (1 to 100, 10 by
  default), or `{"body": …, "as": "shell", "thickness": 2.0}` (mm). Left
  out when empty; older files read as before.
- **Commands:** `add_simulation_study` and `edit_simulation_study` take
  `idealisations` (the list replaces the study's; an empty one makes every
  body solid again).
- **Check** (the study's own): beams and shells only in a static study,
  without mesh convergence, contacts that open and slide or bolts; each of
  one of the study's bodies, once; a thickness positive, 1 to 100
  elements: "Simulation1: beams and shells are for static studies only".
- **A beam** is read from the body's analysis surface (no kernel): its
  axis is the principal axis of the body's volume with the largest
  spread, through its centroid, from end to end; its section the body cut
  across its middle, given to the solver's section solver (area, centroid,
  second moments and principal axes exactly; the torsion constant, the
  shear centre and the shear areas from Saint-Venant's torsion and flexure
  problems on quadratic triangles). Refused in words: "body Rail cannot be
  a beam: it is not slender enough to be a beam: its length is less than
  twice its width", "… its middle section falls apart into separate
  pieces". The member is divided into `elements` Timoshenko elements
  (exact for end loads and even loads along it) plus a node where another
  member's end meets it.
- **A shell** lies on the mid-surface: planar faces facing away from each
  other and coaxial cylindrical faces whose distance (or radii's
  difference) is the thickness within 15 % are paired, one face of each
  pair carried half way to the other (the same side throughout, through
  the faces that share points); every other face must be a thin edge
  (its area at most three quarters of the thickness times its perimeter).
  The mid-surface's triangles are refined to the study's largest element
  size (by halving, at most six times) and each split into three MITC4
  quadrilaterals. A body whose mid-surface cannot be found ("it has no two
  faces 2 mm apart", "a face of it is neither one of two faces the
  thickness apart nor a thin edge") **stays solid**: it is meshed and
  solved as a solid, and the results say why.
- **Connections:** a member's end within the sum of two members' section
  half widths (their largest distance from their axes) and the contact
  tolerance of another member is joined to it (at its end when within its
  half width of it, else at a node put into it); the members meeting at a
  joint and the shell nodes within the end's half width and half the
  thickness move with the joint's node as a rigid body (kinematic
  couplings, eliminated exactly); the solid surface nodes under its
  section (at least the nearest six when the solid's mesh is coarser than
  the section) carry it by a distributing coupling: the joint's node
  follows their mean displacement and least-squares rotation and spreads
  its force and moment over them, so the solid's face keeps its shape
  (rigid only when a support holds the joint's node; nodes on a line are
  refused, "coupling Joint 1's nodes lie on a line, so it cannot carry a
  turn"). A shell's boundary node coupled rigidly to the solid surface
  nodes within three quarters of its thickness. Bonded contacts
  between solid bodies are tied, and a BUILD joint sets
  its member end rigid or pinned
  ([BUILD joints, sheet metal shells and member diagrams](#simulation-build-joints-shells-and-members)).
- **Supports and loads** name faces (and a beam's edges) as on a solid: a
  beam's end face (its faces' points within the section's half width of
  an end along the axis) holds or loads that end's node, another face the
  whole member; a force on a side face is spread along the member, a
  pressure on a beam face becomes the force `−p Σ n dA` on it. A shell's
  face of a pair picks the mid-surface under it (a pressure on the other
  face of the pair pushes the other way), a thin edge face the boundary
  nodes within 0.6 of the thickness of it. Beams and shells take Fixed
  (all six degrees of freedom) and Displacement along the global axes
  (the displacements, rotations free), forces, pressures (not on a
  shell's edge) and gravity; also Frictionless, Pin and
  Displacement along other axes, moments, remote and bearing loads (the
  section linked above).
- **Results** (the results file's version 6 adds the beams' and shells'
  section): the solid bodies' results as before (`mesh`, cases, reactions
  added up per support over solids, beams and shells). `simulation_results`
  and the solve's answer add `members` (each `name`, `length` and per case
  `load_case`, `max_equivalent`, `max_displacement` and `stations` from
  its start: `at` (mm), `axial`, `shear` (along the section's principal
  axes 1 and 2), `torsion`, `bending` (about axes 1 and 2), `normal_max`,
  `normal_min`, `shear_stress` (the torsion's and both shear forces'
  largest, added), `equivalent` (√(σ² + 3τ²) of them, an upper bound of
  the von Mises stress), `displacement` and `rotation`), `shells` (each
  `name`, `thickness` and per case `max_von_mises_bottom`,
  `max_von_mises_top`, `max_displacement`), per case `beams_and_shells`
  (`max_displacement` of their bodies' surfaces with the point, and
  `max_von_mises`, the members' largest `equivalent` or the shells' largest
  face stress, with its `body` and the body's `tensile_strength`; a shell's
  has no `at`), and `beams_and_shells` (the model's `members`,
  `beam_elements`, `shells`, `shell_elements`, `couplings` and
  `stays_solid`, the bodies that stayed solid with why). A case's own
  `max_displacement`, `max_von_mises`, `min_safety_factor` and
  `min_tensile_factor` are over every body, solid, beam or shell.
- **Field:** `simulation_field` adds the beam and shell bodies' own
  surfaces: each point moved with the member (or nearest shell node) as a
  rigid section, `scale` times; a beam's stress the axial and bending
  stress at the point with its section's largest shear stress (the
  torsion's and both shear forces'; exact on a twisted round bar, elsewhere
  not less than the stress there), a shell's the stress of
  its top or bottom face (their mean on a thin edge). The displacement
  quantities and every stress quantity work.

| Extends | Fields | Answer |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | also `idealisations` | as before |
| `simulation_results`, `solve_simulation_study` | as before | also `members`, `shells`, `beams_and_shells`, per case `beams_and_shells` |
| `simulation_field` | as before | also the beam and shell bodies' surfaces |

Tests: `core.fea` (`core/fea/tests/structure/`: sections against
Saint-Venant's series, a round tube and a thin channel's shear centre; a
cantilever (tip force, uniform load) exact against Timoshenko's beam, a
pinned end as a propped cantilever, a portal frame with fixed and hinged
bases against the slope-deflection method; simply supported plates thin
(Kirchhoff) and thick (Mindlin) against Navier's series, a clamped thin
plate, a plate turned in space; a beam coupled to a solid, a solid bar's
twist against its beam model, a shell strip carrying a beam; each with a
convergence check), `core.model` (`core/model/src/simulation/structural_tests.rs`:
the file form and checks, a beam and a shell read from box surfaces, a
cantilever beam body, a clamped plate as a shell, a beam standing on a
solid), the UI tests `ui-simulate-beam-test.sh`.

## Simulation: the GPU

The iterative solver's products and multigrid
preconditioner, and topology optimisation's voxel solver, run on a compute
backend (`mitcad-fea`'s `compute`, `core/fea/README.md` "Phase 8"): the
CPU, or the GPU through wgpu (Vulkan, Metal, DX12) in single precision
inside the CPU's double-precision outer iterations, to the same tolerance
(the displacements within 1e-6 of the CPU's). The GPU is used for a model
the iterative solver solves with at least 200 000 unknowns when the
computer has a GPU that computes and the solve allows it; smaller models,
the direct solver, meshing and assembly stay on the CPU, and so does a
model larger than the GPU's buffers or free memory, or, on a GPU that uses
the computer's own memory, one whose copy does not fit in the memory the
solver may use beside what the CPU holds of it, which the answer's
`solver.fallback` says ("Simulation: the solving device"). The
results and their key do not depend on where they were computed.

| Extends | Fields | Result |
|---|---|---|
| `solve_simulation_study` | also `gpu` (default true; false: the iterative solver stays on the CPU; the app passes Preferences' *Use the GPU for large simulations*) | as before; a GPU that stops while solving refuses the solve in words (`the GPU stopped while solving: turn off the GPU for simulation in Preferences to solve on the CPU`); a model that fits neither in the GPU's memory nor, solved on the CPU in its place, in the computer's is refused too (`the model fits neither in the GPU's memory nor in the computer's free memory; a larger Element Size in Mesh Settings needs less`) |

On Windows an Intel GPU with the older line of Intel's driver (UHD Graphics
620, for one) computes over DX12, never over Vulkan, whose driver would end
the program; the solving device then says `(DX12)`.

`mitcad-cli simulate … --cpu` sends `"gpu": false`. Why the GPU stopped, or
that its memory was full, in the device's own words, is written on standard
error (`GPU stopped: …`, `GPU memory full: …`) and in the app's log.

Tests: `core.fea` (`core/fea/tests/solver/gpu_backend.rs`),
`core.tetmesh` (`gpu_backend_matches_the_cpu_on_the_phase_1_cases`: the
GPU against the CPU on the linear static verification cases). A machine with
no GPU adapter at all skips those comparisons.

## Simulation: bodies in their occurrences

A study takes each body
where the design places it, not in its component's own coordinates: the
body's shape is moved by its occurrence's placement (nested placements and
a flexible occurrence's joints included, `Document::path_transform`)
before it is meshed, searched for contacts (`find_simulation_contacts`,
automatic contacts) and for bolts (`find_simulation_bolts`, a body bolt's
section found on its shank), so every study input and result is in the
design's coordinates: loads' and supports' axes, remote load points,
bolt sections, probes (`simulation_results` `at`, `simulation_report`
`probes`) and the results views (`simulation_field`, `simulation_mesh`).

- **Which placement.** A study body keeps the occurrence path it was
  picked in (the file form's `occurrence`) and is placed through it;
  without one (as `add_simulation_study` takes bodies by uid or name), by
  its component's first placement. The root's bodies and those of a
  component placed nowhere stay where they are. A component placed more
  than once is studied in each placement listed, each a study body of its
  own ([Simulation: a component placed
  repeatedly](#simulation-a-component-placed-repeatedly)).
- **Names.** Faces, edges and vertices keep their names when the body is
  placed: supports, loads, contacts and bolts name them as before.
- **Results key.** The key follows each body's placement: moving an
  occurrence makes a study's results out of date (`current: false`). A
  study whose bodies are all where their components' coordinates put them
  keeps the key it had, so results cached before stay current.
- **Refusal.** A body the kernel cannot move is refused in words (`body
  Bolt cannot be meshed: it cannot be placed where its component is: …`;
  `find_simulation_contacts` and `find_simulation_bolts`: `… body Bolt
  cannot be placed where its component is: …`).

No command or field is new. Code: `core/model/src/document/simulation_placement.rs`
(`Document::simulation_body_placement`, `Document::simulation_body_shape`),
`core/model/src/simulation/cache.rs` (`placements_key`).

Tests: `core.model` (`simulation::tests::the_key_follows_where_the_bodies_are_placed`),
`cli.simulation_moved_occurrence` (`tools/cli/tests/simulation_moved_occurrence.json`:
a bolt body with a modelled M8 thread in an occurrence moved to
(100, 0, 20) through two plates of the root, one bolt found with its
section at (100, 0, 16); a cantilever in an occurrence moved to
(0, 100, 50) solved, a probe in its placed middle inside the mesh and the
same point in its component's coordinates outside; the occurrence moved
again, the results out of date).

## Simulation: a component placed repeatedly

A component placed more
than once (one screw component in several holes) is studied in each
placement listed: a study body is a body with the occurrence path it is
in, and the same body with two paths is two study bodies, each meshed,
searched for contacts and bolts, loaded and solved where its placement
puts it.

- **Bodies in commands.** `add_simulation_study` and
  `edit_simulation_study` take each of `bodies` as before (a uid or a
  name: in the file form without `occurrence`, placed by its component's
  first placement) or as `{"body": "F1.b0", "occurrence": "O2"}` (as
  `set_isolation` takes a body): the body by uid or name, the occurrence
  path from the root by uids (`"O1/O4"`) or names (`"Arm:1/Screw:2"`),
  kept as the study body's `occurrence` (uids). An occurrence that is not
  there is refused (`there is no occurrence …`); a path that does not
  end in the body's component is refused (`<study>: body … is not in the
  component that its occurrence places`), and so is one body twice in the
  same placement (`<study>: body … is listed more than once in the same
  placement`; a body given without a path is in its first placement, so
  `"F1.b0"` and `{"body": "F1.b0", "occurrence": "O1"}` are the same
  placement when `O1` is the first).
- **Names.** A body the study has in more than one placement is named
  with its placement wherever the study names it in words: the
  `simulation_studies` query's `body_names` (`Body1 in Screw:2`), the
  check's problems, the results' bodies (the probe's `body`, the mesh's
  bodies), the report, and the refusals of a solve, `find_simulation_contacts`
  and `find_simulation_bolts`.
- **Bolts.** A bolt body's file form takes `occurrence` (uids, left out
  when empty) beside `body`: the study body it is on is the one with the
  same body and path; when either path is left out, the body's only
  placement in the study (`SimulationStudy::body_index`). A bolt that
  names no placement of a body the study has in several is refused
  (`<study>: bolt …: its body is in the study in more than one placement;
  pick it in the placement meant`), as is one on a placement the study
  does not have (`… its body is not in the study in that placement`).
  `find_simulation_bolts` finds one bolt per study body: a screw placed
  twice through two plates is two bolts, each with the study body's
  `occurrence` and the section on its own shank. A fresh finding keeps
  each automatic bolt on its own placement (its name, preload and
  suppression), and a bolt added by hand on one placement keeps only that
  placement from being proposed again. A bolt body's section left out is
  found on its own placement's shank.
- **Per body, every placement.** These name a body by uid and apply to it
  in every placement the study has it in: a material override
  (`materials`), a nonlinear study's plastic body (`nonlinear.plastic`; a
  law taken from the material is that of the body's first placement in
  the study), an idealisation (`idealisations`, beam or shell), and a
  heat generation's `bodies` (heated in each placement).
- **Faces, edges and vertices.** They have the same names in every
  placement of a body, so a support, a load or a thermal condition naming
  them applies in each placement (a total force, moment or remote load is
  shared among them; a pressure acts on each). A bolt connector on such a
  body is refused (`bolt Bolt1 names faces of body Bracket, which the study
  has in more than one placement: a connector is one bolt, so model the
  bolts as bodies there`).
  The `simulation_check` query says so in its new `notes`, which do not
  keep the study from being solved: `support Head names faces of body
  Body1, which the study has in 2 placements: it applies in each of
  them` (a load other than a pressure adds `, its total shared among
  them`). It says the same of a name that two of the study's bodies have, as
  the two pieces of a split body both have the cut face's: `load Force1
  names faces that the bodies Body1 and Body2 both have, as pieces of one
  body do: it applies on both of them, its total shared among them`.
  Contacts need no note: a contact ties only the faces that come
  within its tolerance of each other, so each placement's faces are tied
  where they touch (`find_simulation_contacts` finds a row per pair of
  study bodies, each placement on its own). A local mesh size applies in
  each placement too.

The `simulation_check` query answers `notes` (an array of texts, empty
when nothing applies) beside `ready` and `problems`.

Code: `core/model/src/document/simulation_placement.rs`
(`Document::simulation_body_path`, `simulation_body_label`,
`check_simulation_placements`, `simulation_placement_notes`),
`core/model/src/simulation/mod.rs` (`SimulationStudy::body_index`,
`placements_of`), `core/model/src/simulation/bolts.rs` and
`bolt_finder.rs` (the bolt's `occurrence`, `merge_found_bolts`),
`core/model-api/src/simulation.rs` (`StudyBodyInput`, `study_body`).

Tests: `core.model`
(`simulation::bolt_finder::tests::a_body_in_two_placements_is_two_bolts`:
the merge and the study's check of two placements) and
`cli.simulation_placed_twice` (`tools/cli/tests/simulation_placed_twice.json`:
one screw component with a modelled M8 thread placed twice, at
(100, 0, 20) and (140, 0, 20), through two plates of the root with a hole
under each: two study bodies named with their placements, two bolts
found, each with its own section at (100, 0, 16) and (140, 0, 16); a
support on the screw's head noted as applying in both placements; the
same placement twice and a bolt naming no placement refused).

## Simulation: glyphs, probes, sections and mesh sizes

More of [Simulation: Show Mesh and the report](#simulation-show-mesh-and-the-report).

- **`simulation_glyphs`** `{"query": "simulation_glyphs", "study": "Bracket"}`:
  where a study's supports, loads and contacts are drawn on its bodies,
  each body triangulated where its occurrence places it. Answers `study`
  and `glyphs`: the supports, then the loads, then each contact's two
  sides (a suppressed contact has none), each with `kind` (`support`,
  `load` or `contact`), `name`, `type` (as the file names it: `fixed`,
  `pressure`, `bonded`, …), a contact side's `side` (0 or 1), its faces'
  `triangles` (nine numbers each), its edges' `segments` (six each: the
  triangulation's sides between the edge's two faces), its vertices'
  `points` (three each), a support's `anchors` (up to twelve per face and
  body, spread by the faces' area:
  `at` on the surface and the outward unit `normal`) and a load's `arrows`
  (`at`, the tip on the body; unit `direction`; `length` in mm; `double`
  for a moment). A force or bearing load points along its force, a
  pressure along its faces' normals pushing in (out for a negative one), a
  moment is one double arrow on its axis beside the middle of what it
  names, gravity one arrow at each body's middle, a remote load one at its
  point (and a double one for its moment). Arrows are scaled to their
  load's value among the study's loads of the same kind (forces, pressures,
  moments, gravity): the largest is 12 % of the bodies' box diagonal, none
  shorter than 35 % of that. Nothing changes.
  Only the bodies that a support, a load or a contact names are
  triangulated: of the others the box counts, for the
  diagonal and gravity's middles, and a study that names nothing answers
  at once. A body's triangulation is kept while its shape and its place
  stay, whatever else changes. In a job a cancel ends the query at once
  while the triangulation goes on for the next one
  (`Kernel::continued_triangle_mesh_faces`), and one that runs for the
  kernel's time limit (300 s) is given up: the body has no glyphs then, as
  one that cannot be triangulated.
- **Probes** kept with a study: `add_simulation_study` and
  `edit_simulation_study` take `probes`, a list of `{"name": "P1", "at":
  [x, y, z]}` (the design's coordinates, mm; the list given replaces the
  study's, an empty one clears them). The file form keeps them (left out
  when there are none). Names must be unique and points finite (`<study>:
  probe P1 is listed more than once`, `… has no finite point`), at most
  100. Probes only read the results: the results key leaves them out
  (`SimulationStudy::solved_part`), so changing them keeps the results
  current.
- **`simulation_field`** takes `probes` (a list as above; the study's when
  left out) and answers `probes`: each one's `name`, `at`, the `body` it
  lies in (null outside the bodies), its `value` of the shown quantity
  there (interpolated in its element: a displacement's size or component,
  a stress or a strain between the averages at the element's nodes, which
  the colors show too, a plastic strain, a temperature
  or heat flux in W/m²; null outside the bodies and for contact results)
  and `drawn`, where the view shows it (moved by its displacement times
  the field's scale).
- **Sections:** `simulation_field` takes `section`: `{"normal": [x, y,
  z]}` with either `"origin": [x, y, z]` (mm) or `"share": s` (0 to 1:
  where the plane lies across the drawn bodies along the normal; 0.5 when
  neither is given). The side the normal points to is taken away: the
  outside's triangles behind the plane are kept, those it crosses clipped
  to it, and the cut face is added where the plane crosses the elements
  (each tet10 split into its eight linear sub-tetrahedra, the values
  interpolated linearly), all at the places the shape is drawn. The
  answer's `section` gives `origin`, the unit `normal` and `cut_triangles`
  (the last triangles of `triangles` are the cut face); `min`, `max`,
  `min_at` and `max_at` are the section's. Refused in words: a zero normal
  (`the section needs a direction across it (its normal)`), a share
  outside 0 to 1, both an origin and a share, and contact results
  (`a section shows displacements, stresses, plastic strain and
  temperatures, not contact results`). `section` is null without one.
- **Local mesh sizes on whole bodies:** a local size of the mesh settings
  takes `bodies` (uids, each one of the study's bodies; `<study>: body …
  has a local mesh size but is not in the study`) beside or instead of
  `faces`, `edges` and `vertices`: `{"bodies": ["F1.b0"], "size": 2}`.
  The body is meshed with that size as its element size in place of the
  study's `max_size`, finer or coarser (the smallest when several name it;
  its smallest element no larger than that); the local sizes on faces,
  edges and vertices still apply (`MeshSettings::for_body`). The report
  lists it as `Local size on 1 body`.
- **The report** lists the study's probes first, each by its name
  (`P1: (50, 5, 10) mm`), then the points the query gives.
- **`simulation_mesh_body`** `{"query": "simulation_mesh_body", "body":
  "Body1", "mesh": {"max_size": 5}, "reference": {…}}`: one body (by uid or
  name; the design's only body when left out, else refused: `name the body
  to mesh: the design has 2 bodies`) meshed by the analysis mesher in its
  own coordinates with the given sizes (the defaults when left out), for
  its checks alone: `body`, `nodes`, `elements`, `size`, `volume`,
  `body_volume`, `volume_difference`, `node_distance`, `faces` (the body's
  face count), `missing_faces`, `straightened`, `unsnapped` and `quality`
  (`min_dihedral`, `max_dihedral`, `min_radius_ratio`,
  `mean_radius_ratio`, `min_scaled_jacobian`, `min_jacobian_ratio`,
  `slivers`, `radius_ratios` in ten bins). With `reference` (the stored statistics of a reference mesh of the same
  body at the same size, as `tools/mesher-reference/netgen-reference.py`
  writes them) it also answers `reference`: `tool` and `failures`, each
  place this mesh is worse in words (empty: no worse): a face count other
  than the reference's, a face lost where the reference meshed every face,
  a lower worst radius ratio or smallest dihedral angle, a higher largest
  dihedral angle, a lower mean radius ratio, a larger share of elements
  under a radius ratio of 0.3, a volume farther from the body's
  (`core/model/src/simulation/reference.rs`). Nothing changes.

Code: `core/model/src/simulation/glyphs.rs` (`study_glyphs`),
`core/model/src/document/simulation_glyphs.rs`
(`Document::simulation_glyphs`), `core/model/src/simulation/mod.rs`
(`StudyProbe`, `LocalSize::bodies`, `MeshSettings::for_body`,
`SimulationStudy::solved_part`), `core/model/src/simulation/mesher.rs`
(`body_mesh_checks`), `core/model/src/simulation/reference.rs`,
`core/fea/src/cut.rs` (`CutPlane`, `section_field`),
`core/fea/src/surface.rs` (`node_values`, `drawn_places`),
`core/model-api/src/simulation.rs` (`glyphs_json`, `section_of`,
`probe_labels`, `mesh_body_json`). Tests: the model's unit tests
(`glyphs.rs`, `reference.rs`, `tests.rs`: probes and whole-body sizes),
`core/fea/src/cut.rs` (a tet cut exactly), `simulation_report.rs` (a named
probe, a body's size) and `cli.simulation_glyphs_sections` (the real
kernel: glyphs, probes, sections and their refusals, a whole-body size
meshing as the study size, one body's checks against a reference);
`cli.mesher_reference` against the stored reference meshes
(`MITCAD_MESHER_REFERENCE`, skipped without them).

## Simulation: BUILD joints, shells and members

BUILD joints, sheet metal shells and member diagrams (after
[beams, shells and mixed models](#simulation-beams-shells-and-mixed-models);
`core/model/src/simulation/structural.rs`,
`core/model/src/document/simulation_joints.rs`, the solver's `structure`
and `structural_results` modules). What changes from that section:

- **Connections from BUILD's joints.** A study body of a BUILD part placed
  by a joint (`build_place`'s `joint`) and a study body of the part it is
  placed on are joined as the joint leaves them free: no motion free (each
  driven to its value, as BUILD places its parts) is **rigid**, turns only
  **pinned**, a slide **sliding**. A joint of two members acts on the
  placed member's end where it meets the other member, else on the other's
  end where it meets the placed one's side; a joint of a member and a
  shell or a solid on the member's end nearest that body. The end is then
  pinned or rigid as its joint says, whatever the member's `pinned`;
  `pinned` sets the ends at no joint (it applied to both ends before). A
  sliding joint at a member is refused: "joint Rigid2 lets Tube:2 slide on
  the part it is joined to: a beam is joined rigidly or pinned only". The
  joints are part of the results' key, so moving a part or changing its
  joint makes the results old.
- **Bonded contacts between solid bodies** in a study with beams or shells:
  the study's bonded contacts (found automatically or added) whose two
  sides are solid bodies are tied as in a solid study (the mortar tie);
  one with a beam or shell body on a side is left out (the member's
  connection joins it). A contact that opens and slides stays refused by
  the study's check; the solver refuses one too ("contact Contact1 opens
  and slides: a model with beams or shells takes bonded contacts only").
- **Supports on beams and shells:** besides Fixed and Displacement along
  the global axes, **Frictionless** (each point of the picked faces held
  along the face's normal), **Pin** (each point of the picked cylindrical
  faces held radially, tangentially and along the axis as the pin holds
  them) and **Displacement along other axes** (by 0 only: "Support1: a
  beam or shell is moved along other axes than the global ones by 0
  only"). Each point is carried by its member's or shell's node, so the
  held directions are combinations of the node's displacement and
  rotation; a node held two ways by two supports is refused ("supports
  Pin1 and Slide1 hold one node in different ways"). Frictionless and Pin
  take faces, not a beam's edges.
- **Loads on beams and shells:** besides forces, pressures and gravity,
  **Moment** (about its axis), **Remote** (a force and a moment at a point:
  the force shared by the nodes, the moment about their middle with the
  force's moment about it) and **Bearing** (on a beam its force, at its
  end or along it; on a shell the force spread over the face's nodes
  facing its direction by the cosine). On a beam an end face loads that
  end's node, another face every node; on a shell the face's mid-surface
  nodes (a moment as forces square to their offsets from their middle,
  the part about a line the nodes lie along as nodal moments). A beam's
  edge takes a force only ("Load1: an edge of a beam takes a force only;
  pick a face for this load"). A force, a moment, a remote or a bearing
  load is a total: all the faces it names, of beams, shells and solid
  bodies and in every placement, share it by their areas (edges alike). A
  bearing load on a tube's outer face presses the half that faces the
  force. Gravity picks no faces ("Gravity1: gravity
  loads every body; pick no faces for it").
- **Shells of sheet metal bodies:** a sheet metal body modeled as a shell
  takes the mid-surface from its sheet metal model: its faces are paired
  only within one panel (the faces in the panel's plane or the plane the
  thickness off it) or one bend (the cylinders on the bend's axis at its
  inside radius and that plus the thickness), and the thickness is its
  Sheet Rules'. `thickness` may be left out (or 0) for such a body; a
  thickness given must be the Sheet Rules' ("its Sheet Rules make it 1.5
  mm thick: leave the shell's thickness out to take it"). A body that is
  not sheet metal needs a thickness: without one it stays solid, and the
  results say why ("body Plate stays solid: its mid-surface cannot be
  found: it is no sheet metal body, so its shell needs a thickness").
- **Member diagrams:** `simulation_field` takes the quantities
  `axial_force`, `shear_force_1`, `shear_force_2`, `torque` (N) and
  `bending_moment_1`, `bending_moment_2` (N·mm), along the section's
  principal axes 1 and 2, and `size` (mm: how far the largest value
  stands off its member; a tenth of the box around the members' lines when
  left out). The answer is the usual one, undeformed (`scale` 0): the
  member bodies' surfaces valued as their member is where they lie along
  it, and each member's diagram as a band of triangles standing on its
  line (a shear force along its own axis, a bending moment along the axis
  it bends the member towards, the axial force and the torque along axis
  1), its points valued as their stations; plus `diagrams`, each `name`,
  `base` and `outline` (the line's and the diagram's points, x, y, z after
  each other, one per station) and `values`. Refused in words: a study
  without beams ("Simulation1 has no beams, so it has no member
  diagrams") and a section ("a member's diagram has no section: show a
  displacement or a stress to cut the results").
- **Results:** `simulation_results`' `members` add `start`, `end` (the
  member's line) and `axes` (its section's principal axes 1 and 2);
  `beams_and_shells` adds `contacts` (the bonded contacts tied) and
  `joints` (`joint`, `member`, `other`, `connection`: each joint applied).
  The results file's version 8 stores each member's line, axes and the
  range of its body's surface points (a file of an older version is not
  read: the study is solved again).
- **`simulation_studies`** adds `idealised_bodies` to a study with
  idealisations: each idealisation with the body's `name`, `sheet_metal`
  (its shell takes the sheet metal model) and `joints` (`joint`, `other`
  (the other body's name), `connection`), for the Browser's rows.
- **`simulation_glyphs`** adds a glyph of kind `member` per beam (`type`
  `beam`: its line) and per shell (`type` `shell`: the edges of its
  mid-surface) in `segments`.

| Extends | Fields | Answer |
|---|---|---|
| `add_simulation_study`, `edit_simulation_study` | a shell idealisation's `thickness` may be left out on a sheet metal body | as before |
| `simulation_field` | `quantity` also `axial_force`, `shear_force_1`, `shear_force_2`, `torque`, `bending_moment_1`, `bending_moment_2`; `size` | also `diagrams` |
| `simulation_results`, `solve_simulation_study` | as before | `members` also `start`, `end`, `axes`; `beams_and_shells` also `contacts`, `joints` |
| `simulation_studies` | as before | also `idealised_bodies` |
| `simulation_glyphs` | as before | also `member` glyphs |

Tests: `core.fea` (`core/fea/tests/structure/held.rs`: rows along turned
axes hold as the axes do and node forces load as a load on the nodes, a
member on a frictionless plane, a node held two ways refused, two bonded
solid halves carrying a beam as one bar; `mixed.rs`: a member's bending
moment diagram), `core.model`
(`core/model/src/simulation/structural_joint_tests.rs`: a BUILD joint
pinning or holding a member's end, a sliding joint refused, moments,
remote loads and a frictionless end on a beam, a moment on a shell,
bonded solids beside a beam, a shell from the sheet metal model),
`cli.simulation_build_frame` (two synthetic BUILD tubes in line as a
cantilever, the beams listed with their rigid joint and against
Timoshenko's beam), and the UI
tests `ui-simulate-beam-test.sh` (the beam's Browser row, its glyph, its axial
force diagram).

## Simulation studies

Structural analysis of the design's bodies (the data in
`core/model/src/simulation`, the commands in `document/simulation.rs` and
`api/simulation.rs`, the solver in the crate `mitcad-fea`). A study is
definition state, not a timeline feature: saved in the design file
(`simulation`, `{"studies": [...]}`, left out when there are none),
changed by undoable commands that recompute nothing. Its supports and loads
name faces, edges and vertices by their topological names, so they follow
the model; a name none of its bodies has any more stays and is reported by
`simulation_check`. Values are in millimetres, newtons, megapascals and
mm/s². Results are never saved in the design: they are kept in the session
and, when the solve names one, in a results folder (a project's
`.mitcad/cache/simulation`), each file named by the key of its inputs (a
fingerprint of the study, the bodies' shape versions, the materials'
values and the sources of the analysis mesher and the solver the build was
made of): a changed input or a changed mesher or solver gives another key,
so results of other inputs are
out of date (`current: false`) and never shown as current. What is not solved
is not in the key: the study's name, its probes, contacts and bolts that are
`suppressed`, whether the others are `automatic`, and the name of a thermal or
propeller study that it takes temperatures or loads from (that study's own key
counts). So a renamed study finds its results in the folder, and
`solve_simulation_study` of a copy takes them (`from_cache: true`). Results
that an earlier version of MitCad kept with another mesher, solver or form of
the key are not looked for: such a study is out of date once and is solved
again. Tests:
`core.model` (`core/model/src/simulation/tests.rs`), `core.fea`,
`tools/cli/tests/simulation_study.json`,
`tools/cli/tests/opened-design/simulation_study_reopened.json`,
`cli.simulate_refuses_without_mesher`.

```json
{"simulation": {"studies": [{"name": "Bracket", "kind": "static",
  "bodies": [{"body": "F1.b0"}],
  "materials": [{"body": "F1.b0", "material": "shop_steel"}],
  "supports": [{"name": "Wall", "faces": ["F1:side3"], "type": "fixed"},
               {"name": "Hole", "faces": ["F4:bore"], "type": "pin",
                "axis": {"origin": [80, 5, 0], "direction": [0, 0, 1]}}],
  "loads": [{"name": "Tip", "faces": ["F1:side1"], "type": "force", "force": [0, 0, -100]},
            {"name": "Weight", "type": "gravity"}],
  "load_cases": [{"name": "Service", "loads": [["Tip", 1], ["Weight", 1.5]]}],
  "mesh": {"max_size": 2.5}, "solver": {"method": "auto"}, "contact_tolerance": 0.1}]}}
```

- **Study:** `name`, `kind` (`static`: linear static analysis; `modal`
  and `buckling`: [Modal and buckling
  studies](#modal-and-buckling-studies); `thermal` and
  `thermal_stress`: [Thermal simulation
  studies](#thermal-simulation-studies); the other analyses come with
  their phases), `bodies` (each `body`, and
  `occurrence`, a path from the root, for a body placed by a component),
  `materials` (a material id for a body instead of its own; without one
  the body's own, through its occurrence path), `supports`, `loads`,
  `load_cases` (none: one case of every load with factor 1), `mesh`,
  `solver`, `contact_tolerance` (mm, default 0.1: faces of different bodies
  this close count as touching).
- **Supports** (`name`, `faces`/`edges`/`vertices`, `type`): `fixed`;
  `displacement` with `x`, `y`, `z` (any of them, mm) along `axes` (three
  orthonormal right-handed directions; the global ones when left out);
  `frictionless` (faces only: their normal held both ways, symmetry
  planes);
  `pin` (faces only: `axis` `{origin, direction}`, `radial` and
  `tangential` held by default, `axial` free by default; held radially it
  holds the whole hole and also pulls, so the stresses beside the hole need
  a pin's body with a `separating` contact, or a `bearing` load).
- **Loads** (`name`, the entities, `type`): `force` (`force` [N]: the total,
  over faces by area, edges by length or vertices equally, one kind),
  `pressure` (faces, MPa, positive pushing in), `moment` (faces, `axis`,
  `moment` N·mm), `gravity` (no entities, `acceleration` mm/s², default
  `[0, 0, -9806.65]`), `remote` (faces, `point`, `force`, `moment`: carried
  onto the faces by a distributing coupling), `bearing` (faces, `axis`,
  `force` perpendicular to it: a cosine pressure over the loaded half, on a
  part of a bore turned so that it adds up to the force alone; a part that
  cannot carry it is refused).
- **Mesh:** `max_size` (mm; none: a twentieth of each body's box diagonal),
  `min_size` (mm; holes and inside roundings with an exact surface still get
  at least three elements per 90° unless `curvature` asks for fewer, down to
  a fiftieth of the largest size), `curvature` (elements per 90° of arc,
  default 4), `growth`
  (default 1.3), `local` (sizes on faces, edges or vertices, each
  `{faces…, size}`). **Solver:** `method` (`auto`: direct when its factor
  takes at most 2 GiB and fits, iterative otherwise; `direct`; `iterative`),
  `tolerance` (the iterative solver's, default 1e-10). The solver may use
  half of the memory the computer has available (read on Linux, Windows and
  macOS; 4 GiB on a system that does not say), at least 1 GiB; a model that
  needs more is refused, and the error names the size to change (`…; a larger
  Element Size in Mesh Settings needs less`, for a topology study or an infill
  optimization its Voxel Size). A solve the computer has no memory left for,
  although its size was allowed, ends with an error that says so and names the
  same size.
- **Check** (`simulation_check`): a body that is gone, a material without
  a value the analysis needs (`body Body1: Young's modulus not given for
  Steel`; the density when the study has gravity), a face, edge or vertex
  none of the study's bodies has (`support Wall: face F9:top is on none of
  the study's bodies`), a study without supports or loads. A study is
  solved only when its check finds nothing.
- **Solving:** each body is meshed (quadratic tetrahedra), the meshes,
  supports, loads and materials become one problem for `mitcad-fea`, and
  every load case is solved with one factorisation.
- **Meshing** (`core/tetmesh/README.md`): each body on its
  own, at the same time as the others. The body's surface comes from its
  triangulation at analysis tolerances (taken from the study's sizes),
  its faces' exact surfaces and a finer triangulation for its free-form
  faces; FieldCraft's volume mesher (`third_party/fieldcraft`) fills it to
  the sizes, the boundary nodes and the mid-edge nodes on the exact
  surfaces and curves (on the finer triangulation for free-form faces), a
  curved element that would not be valid straightened locally and
  counted. Every boundary triangle carries its face's names, every edge
  segment its edge's and every corner node its vertex's, so the supports
  and loads find them. A body that cannot be meshed is refused in words
  after the others are meshed: `<study>: body Lid cannot be meshed: its
  surface cannot be meshed: it is not closed: 3 edges of its surface have
  a triangle on one side only`. Its progress is the stage `mesh`, before
  the solver's; Cancel stops it as it stops the solver.

| Command | Fields | Result |
|---|---|---|
| `add_simulation_study` | `name` (when left out, the next free name of its `kind`: `Static1`, `Modal1`, `Buckling1`, `Thermal1`, `ThermalStress1`, `Nonlinear1`, `Topology1`, `Aircraft1` for `aerodynamics`, `DropTest1` for `drop`; `Thermal2` when `Thermal1` exists), `kind`, `bodies` (uids or names, or `{body, occurrence}`: the body in a placement, [a component placed more than once](#simulation-a-component-placed-repeatedly)), `materials` (`{body, material}`, the body by uid or name), `supports`, `loads`, `load_cases`, `mesh`, `solver`, `contact_tolerance` (each in the file form above) | `name`; undo step `Add Bracket` |
| `edit_simulation_study` | `name`, `new_name`, and any of the parts of `add_simulation_study`: each one given replaces the study's | `name`, and `settings_off` when [bodies taken off](#simulation-bodies-taken-off-a-study) had settings; undo step `Edit Bracket` (none when nothing changes) |
| `delete_simulation_study` | `name` | undo step `Delete Bracket` |
| `copy_simulation_study` | `name`, `new_name` (`<name> Copy`, numbered when taken, when left out) | `name`; the study's type, bodies, settings, materials, supports, loads, contacts and probes, without its mesh and results; undo step `Add Bracket Copy` |
| `solve_simulation_study` | `name`, `cache` (a results folder: current results are taken from it, new ones written to it), `vtk` (a `.vtu` file of one load case: the mesh with the displacement, von Mises, stress and strain averaged at the nodes, the shear strains the tensor's components, half of the engineering ones, the body per cell), `load_case` (the VTK file's; the first when left out) | `study`, `from_cache`, `file` (the results file written), `vtk`, and the results in brief as `simulation_results` gives them; refused in words while the check finds problems |
| `clear_simulation_cache` | `cache` (the folder) | `removed`: the results files removed |

| Query | Fields | Result |
|---|---|---|
| `simulation_studies` | | each study in its file form, with `body_names`; a study this version of MitCad cannot open has only `name`, `identity`, `available` (false) and `why` (in words): it stays in the design as it is, and `delete_simulation_study` alone takes it |
| `simulation_check` | `study` | `study`, `ready`, `problems` (in words), `notes` (in words, not problems) |
| `simulation_results` | `study`, `load_case` (one; all when left out), `at` (a point to probe, mm) | `solved` (false when the session has no results of the study), `current` (whether they are of the design as it is now), `key`, `bodies`, `mesh` (`nodes`, `elements`, and `bodies`: per meshed body the checks after meshing: `body`, `nodes`, `elements`, `size` (the largest element, mm), `volume` and `body_volume` (mm³) with `volume_difference` (the mesh's over the body's, minus 1), `node_distance` (the largest distance of a boundary node from its face's surface, mm), `missing_faces` (faces left without a boundary triangle), `straightened` (curved edges kept straight, or curved part of the way, to keep their elements valid and not nearly flat), `unsnapped` (boundary nodes left short of their surface for the same reason), `quality` (`min_dihedral`, `max_dihedral` in degrees, `min_radius_ratio`, `mean_radius_ratio`, `min_scaled_jacobian`, `min_jacobian_ratio` (the curved elements' smallest Jacobian over their straight-sided shape's: 1 when all are straight, near 0 for one folded nearly flat; the mesher keeps at least 0.1), `slivers`, `radius_ratios`: the elements counted by radius ratio in tenths, 0 to 1), `coarse_curves` (rounded faces with fewer elements than the `curvature` asks for, the smallest element being too large for them), `notes` (the mesher's stages that stopped early); and `warnings`: what the mesh makes less sure in the results, in words: elements too large for how a thermal stress study's temperature curves through them, a volume more than 1 % off, faces left out, a mesh that ran out of elements, too few elements on small rounded faces, a nearly flat element at a body's largest stress, which may then read too high, and in a modal or buckling study elements more than 8 times as long as a body's walls are thick, which make its frequencies or multipliers read too high; and, only when there is such an element, `flat_at_peak`: per load case and body its most stressed node's place `at` (mm), `body`, `load_case` and its `jacobian_ratio`), `solver` (`method`, `dofs`, `memory` in bytes, `device`: what the solves ran on), `units`, `cases` (each `name`, `max_displacement` and `max_von_mises` with their `value` and the node's place `at`, `min_safety_factor` (yield strength over von Mises, bodies with a yield strength only), `reactions` per support (`force`, `moment` about the origin), `iterations`), `probe` (with `at`: the `body` and per case the `displacement`, `von_mises`, `principal`, `stress` and `strain` there, as the colors show them, or `outside`; both lists are xx, yy, zz, xy, yz, zx, and a shear strain in it is the tensor's component, half of the engineering shear strain `simulation_field` gives: G is the shear stress over twice it) |
| `simulation_cache` | `cache` (the folder) | `files`, `bytes` |
| `simulation_field` | `study`, `load_case` (the first when left out), `quantity` (`displacement` by default, `displacement_x`, `displacement_y`, `displacement_z`, `von_mises`, `max_principal`, `min_principal`, `tresca`), `scale` (the deformed shape's displacement scale; 0: undeformed; left out: the largest displacement a twentieth of the mesh's size) | `solved`, `current`, `load_case`, `quantity`, `unit` (`mm` or `MPa`), `scale`, `min`, `max`, and the outside of the mesh as `points` (x, y, z after each other), `values` (one per point, stresses averaged at the nodes) and `triangles` (three point indices each, counter-clockwise from outside): the results view's colour contours |

`mitcad-cli simulate <design> <study> [--cache <folder>] [--vtk <file.vtu>]
[--load-case <name>]` solves a study headless and prints the command's
answer.

`{"query": "simulation_cache", "cache": "results/simulation"}` answers how
many results files a results folder holds and their size; `{"cmd":
"clear_simulation_cache", "cache": "results/simulation"}` removes them.

## Thermal simulation studies

Heat conduction and thermal stress (the data in
`core/model/src/simulation/thermal.rs`, the
solver in `mitcad-fea`'s `thermal.rs` and `analysis.rs`). A thermal study is
steady unless it has `over_time`
([below](#thermal-studies-over-time)). Two more `kind`s
of the studies above, with the same commands, queries, results folder and
undo:

- **`thermal`:** steady conduction on the same quadratic tetrahedra,
  under the study's `thermal` conditions; it takes no supports, loads or
  load cases. Each body's material needs its thermal conductivity
  (`thermal_conductivity`, [Material properties](app-and-agents.md#material-properties)).
- **`thermal_stress`:** a static study (supports, loads and load cases as
  above) whose bodies also expand by `α (T − T_ref)`: the thermal strain
  combined with the structural loads, in every load case. Its
  `temperatures` say where `T` comes from: `{"study": "Heat"}` (a thermal
  study of the design: its conditions solved again on this study's mesh,
  its materials' conductivities) or `{"uniform": 120}` (°C, every body),
  and `reference` (°C, the strain-free temperature, default 20). Each
  body's material needs its elastic values and its coefficient of thermal
  expansion (`thermal_expansion`); it needs no loads.

```json
{"name": "Heat", "kind": "thermal", "bodies": [{"body": "F1.b0"}],
 "materials": [{"body": "F1.b0", "material": "shop_steel"}],
 "thermal": [
   {"name": "Hot", "faces": ["F1:side3"], "type": "temperature", "temperature": 100},
   {"name": "Air", "faces": ["F1:side1"], "type": "convection", "coefficient": 25, "ambient": 20},
   {"name": "Sun", "faces": ["F1:top"], "type": "heat_flux", "flux": 800},
   {"name": "Coil", "type": "heat_generation", "power": 50000, "bodies": ["F1.b0"]},
   {"name": "Glow", "faces": ["F1:side0"], "type": "radiation", "emissivity": 0.9, "ambient": 20}]}
{"name": "Expansion", "kind": "thermal_stress", "bodies": [{"body": "F1.b0"}],
 "supports": [{"name": "Wall", "faces": ["F1:side3"], "type": "fixed"}],
 "temperatures": {"study": "Heat", "reference": 20}}
```

- **Thermal conditions** (`name`, `type`, and the entities): `temperature`
  (faces, edges or vertices held at `temperature`, °C); `heat_flux` (faces,
  `flux` W/m² into the bodies, negative out); `heat_generation` (no
  entities: `power` W/m³ in `bodies`, uids, every body of the study when
  left out); `convection` (faces, `coefficient` W/(m²·K) above 0,
  `ambient` °C: `h (T − T∞)` leaves each face); `radiation` (faces,
  `emissivity` above 0 and at most 1, `ambient` °C: `ε σ (T⁴ − T∞⁴)` in
  kelvins leaves each face, nonlinear, solved by Newton's method to a
  change below 1e-10 of the largest absolute temperature, at most 50
  iterations). Faces with no condition are insulated. Names are unique in
  the study; temperatures above absolute zero.
- **Units:** temperatures °C, the conductivity W/(m·K), fluxes W/m²,
  heat W (the solver works in mm and mW: 1 W/m² is 0.001 mW/mm²).
- **Check** (`simulation_check`), besides the faces, edges and vertices
  the conditions name: a thermal study's body without a conductivity
  (`body Body1: thermal conductivity not given for Steel`), a study
  without conditions or without a fixed temperature, convection or
  radiation (then its temperature is not determined); a thermal stress
  study's body without its elastic values or its expansion, its
  temperatures' study gone or of another kind (`there is no thermal study
  Heat to take the temperatures from`), that study's conditions on faces
  this study's bodies do not have (`the temperatures' study Heat: Hot:
  face F9:top is on none of the study's bodies`), a study without
  supports. `add_simulation_study` and `edit_simulation_study` refuse a
  `temperatures.study` that names no thermal study, thermal conditions on
  another kind, supports or loads on a thermal study, and a thermal stress
  study without `temperatures` (`uniform` or `study`, not both).
- **Commands:** `add_simulation_study` and `edit_simulation_study` take
  `thermal` (the conditions) and `temperatures`; `edit_simulation_study`
  also `kind` (changing a study to another kind drops `temperatures`
  unless it becomes a thermal stress study; its parts must suit the new
  kind).
- **Key:** a thermal or thermal stress study's results key also follows
  each body's conductivity and expansion, the conditions solved and the
  key of the thermal study its temperatures come from: changing that study
  puts the thermal stress study's results out of date.
- **Results** (`simulation_results`, the solve's answer): `units` adds
  `temperature` (°C), `heat_flux` (W/m²) and `heat` (W); `thermal` (null
  for a static study and a thermal stress study at one temperature) holds
  `min_temperature` and `max_temperature` (each `value`, `at`),
  `max_heat_flux` (`value` W/m², `at`), `heat` (per condition its
  `condition` and the `heat` W flowing into the bodies through it; a fixed
  temperature's is the balance at its nodes, and the heats sum to zero)
  and `iterations` (Newton's, 1 without radiation). A thermal study has no
  `cases`; a thermal stress study's cases are static results whose
  stresses are those of the strain less the thermal strain (the strains
  are the total ones). A probe (`at`) adds `temperature` and `heat_flux`.
- **Field** (`simulation_field`): `quantity` `temperature` (°C, the
  default of a thermal study), `heat_flux` (its size, W/m², averaged at
  the nodes), `heat_flux_x`, `heat_flux_y`, `heat_flux_z`; undeformed,
  `load_case` null. A study without temperatures refuses them in words.
- **VTK file:** a thermal study's `vtk` holds `temperature` and
  `heat_flux` (W/m²) at the nodes; a thermal stress study's is its load
  case's, as a static study's.
- **Results file:** version 3 of the results format adds the heat
  conduction's results after the load cases (results of the earlier
  versions have another key and are solved again).

Tests: `core.fea` (`core/fea/tests/thermal`: a wall with convection and
one generating heat, exact on every mesh with both solvers; a tube
generating heat, its error falling with refinement and below 1 % of the
temperature rise on the finest mesh; a wall radiating; a free bar heated
expanding by `α ΔT L` without stress and a held one taking `−E α ΔT`;
temperatures of a heat conduction linear along a bar free to bend its
cross-sections (no stress); heat combined
with a pull; the refusals; the results file, field, probe and VTK file),
`core.model` (`core/model/src/simulation/thermal_tests.rs`: the file form,
the checks, the studies on plain-data meshes in watts, the key),
`cli.simulation_thermal_study` (the commands and checks on the real
kernel).

## Simulation: the mesher's diagnosis

`simulation_mesh_body` with `diagnose` (`{"seconds": 120}`) answers the
mesher's diagnosis of the body instead of its checks, for a body whose mesh
has far more elements than a reference mesher's at the same largest size,
or takes long (`core/tetmesh/src/diagnosis.rs`,
`tools/mesher-reference/diagnose.py`):

- `size_field`, read without meshing, with the mesh's own settings:
  `largest`, `floor` (the smallest element; less is asked only on holes and
  inside roundings it is too large for), `grading`,
  `arc_degrees`, `elements_across_walls`; the `surface` (`points`,
  `triangles`, `faces`, `free_form_faces`, and its `sizing` to the field
  before the volume: `given_points`, `given_triangles`, `points`,
  `triangles`, `splits`, `flips`, `rounds`, `passes`, and `stopped`, why
  edges were left longer than the size, or null, `given_needles` and
  `needles`, the triangles with an angle below 5° before and after, and
  the remeshing's `collapses` of short edges and `moves` of points along
  the exact surfaces, and `unrelaxed`, true when the remeshed surface
  crossed itself and the body was sized by splits and flips only, and
  `lifted`, the points on free-form faces put onto their finer reference
  triangulation, and `snapped`, the points put onto their faces' exact
  surfaces and curves after the remeshing) and its
  `constrained` Delaunay tetrahedralisation (`points`, `tets`, `volume`,
  and `refused`: null, or why the sized surface's was refused, `reason`, and
  the face nearest where it stopped, `face`, `name`, `kind`, `radius`, its
  sized `triangles` and `needles`; then the counts, the volume and the
  element counts are those of the kernel's surface before the sizing); the element counts
  (`elements`, `at_least` when counting stopped at 100 million, at 10
  million for a face) of the
  `uniform` field (the largest size everywhere), the whole `field` and each
  of its `sources` alone (`source`: the curvature of the exact surfaces,
  the curvature estimated from the free-form faces' triangles, thin walls,
  local sizes, the body's short edges, thin walls' concave faces; its `samples` below the largest size and its `smallest`);
  and the `driving_faces`, the eight adding the most elements: `face` (its
  index), `name`, `kind`, `radius`, `area`, `samples`, the `smallest` size
  asked and its `source`, and the elements its samples alone `adds`. An
  element count is the volume integral of 6√2 / h³, regular tetrahedra of
  the field's size h. `expected` is about how many elements the mesh will
  have: 0.84 of the whole field's, and what the triangles of the sized surface
  bring over that.
- `run` (left out with `"seconds": 0`): the body meshed as a study meshes
  it, stopped after `seconds` of meshing (none: no limit; the Diagnosis
  stage's own time is not counted, so a body stops where a study's mesh
  of it would): `outcome` ("meshed",
  "stopped at the time limit", or why the mesher refused, in words),
  `refused` (the volume mesher's own words when it refused the
  tetrahedralisation or the quality mesh, naming the count, facet or
  segment a limit was reached at; null otherwise),
  `meshed`, `seconds`, `limit`, the `phases` (each `stage` and its
  `seconds`: Surface, Surface sized to the field, Constrained Delaunay,
  Size field and coarsening, Refinement round 1 to 3, Improvement pass 1
  to 10, Snapping to the geometry, Diagnosis, Elements), the surface's
  `sizing` (as above), `sizing_seconds` (the stage Surface sized to the
  field by its parts: `field`, the size fields read from the surfaces;
  `split`, the splits and flips; `relax`, the remeshing rounds; `check`,
  the volume mesher's check of each sized surface), `constrained_points` and
  `constrained_tets`, and when it meshed, `mesh`: `collapsed`, the
  refinement `rounds` (`interior`, `boundary`, `skipped`, `stopped`),
  `odt_moves`, `improvement_passes`, `improvement_inserted`, `notes`,
  `elements`, the elements by their mean edge over the field's size at
  their centroid (`size_ratios` and, for those on the boundary,
  `boundary_size_ratios`, in the bins of `size_ratio_bins`: under 0.25,
  0.5, 0.75, 1, 1.5 and the rest), the `fine_faces` with the most
  boundary triangles under half the field's size (`face`, `name`,
  `triangles`, `below_half`, `smallest` ratio), and the
  `worst_elements`, the five with the lowest radius ratio, the worst
  first: `radius_ratio`, `quality` (the volume mesher's own measure, see
  `quality` below), `min_dihedral` and `max_dihedral` (degrees),
  `edge_ratio` (the shortest edge over the longest: near 0 for a needle or
  a wedge, not for a flat sliver), `size_ratio` (the mean edge over the
  field's size, or null), `boundary_faces` and `boundary_corners` (how many
  of its faces and corners are on the boundary) and the body's `faces` its
  corners lie on (`face`, `name`, `kind`). Also in `run`:
  `steiner`, the points the constrained Delaunay tetrahedralisation added
  on the sized surface's edges to make them edges of its tetrahedra
  (`total`, on edges `inside` one face and `between` two, and the eight
  `faces` with the most: `face`, `name`, `kind`, `radius`, `inside`,
  `border`), or null when it was not made; and `quality`, the elements'
  worst quality stage by stage in the volume mesher's own measure (the
  smallest sine of an element's dihedral angles, or its weighted scaled
  Jacobian when lower; 1 at best, 0 flat): `constrained` and
  `constrained_radius_ratio` (the tetrahedralisation the refinement starts
  from), `improvement` (after each improvement pass) and `meshed` and
  `meshed_radius_ratio` (the mesh made, its corners on the exact geometry;
  null when it was not made).

With `"surface": true` in `diagnose` the answer also has the body's
`surface` as the volume mesher takes it, to mesh it again
without the model (`core/tetmesh/examples/mesh_surface.rs`):
`triangulation` (`points`, `triangles`, `faces`), the faces' `surfaces`
(`{"plane": {point, normal}}`, `cylinder` with `origin`, `axis`,
`radius`, `cone` with also `half_angle`, `sphere` with `center`, `radius`,
`torus` with `center`, `axis`, `major`, `minor`, or `"other"`), the finer
`reference` triangulation or null, the body's `volume` and the mesh's
`sizes` (`max_size`, `min_size`, `curvature`, `growth`).

Refused in words only where the body's surface cannot be had or its size
field read (`<body> cannot be diagnosed: …`). Nothing changes.

| With variants | Fields | Result |
|---|---|---|
| `simulation_mesh_body` | also `diagnose` (`seconds`, `surface`) | `body`, `surface_seconds`, `size_field`, `run`, `surface` |
| `simulation_mesh_body` | also `estimate` (true) | also `estimated_elements` |

`"estimate": true` adds what `simulation_mesh_estimate` would say of the body
at these sizes before meshing it, beside the finished mesh's `elements`;
`cli.mesher_reference` lists the two for each body it meshes and holds each
estimate to how far off it may be (`tools/mesher-reference/estimates.txt`).

Tests: `core.tetmesh` (`tests/mesher/diagnosis.rs`: a box asks for nothing
below the largest size and its count is its volume over regular
tetrahedra of that size; a
tube's bore curvature named as the source and face asking for smaller
elements; a tube's run naming its Steiner points by
face, its worst quality by stage and its worst elements;
`tests/mesher/surface_sizing.rs`: a thin
cylinder's tetrahedralisation needs few points beyond its sized surface).

Every study mesh now starts from the surface sized to the field
(`core/tetmesh/README.md`, "The surface sized to the field"): the kernel's
long, thin triangles no longer make the constrained Delaunay
tetrahedralisation add points along them, which refused long profiles as
needing too many elements and made plates mesh several times finer than
their size field.

The size field is the study's mesh settings only (the largest and
smallest size, curvature, growth and local sizes); thin-wall sizing is off
(`elements_across_walls` is 0). At the thickness itself it asked up to 40
times the reference mesher's elements at the same largest size; at three
times the thickness thin plates asked five to seven times the elements
without any more of the reference bodies meshing. The improvement's
vertex insertions are limited to half the constrained
tetrahedralisation's tetrahedra (at least 1 000), not 50 000 for every
body.

## Simulation: results read from a folder

`simulation_results` takes `cache` (a results folder, as
`solve_simulation_study` takes it): when the session has no current
results of the study, current ones the folder holds are read and kept in
the session, as Solve takes them, without solving; with neither the
answer is `solved: false` as before, and so it is for a study added in this
session [before its first solve](#simulation-whose-results-they-are).
A study's eye in the Browser reads
a design's results this way after the design is opened again. With
`cache` the query reads files (file IO, as
`simulation_cache`).

```json
{"query": "simulation_results", "study": "Bracket", "cache": "results/simulation"}
```

## Simulation: each study's material of a body

The `simulation_studies` query gives each study's `body_materials`, one
per body in the order of `bodies`: `body` (and
`occurrence`), `name` (as `body_names`), `material` and `material_name`
(what the study uses), `override` (true when the study's `materials`
names one for the body: the study's own, used by this study only), `own`
and `own_name` (the body's own material through its occurrence path, which
an override never changes) and `own_set` (false when nothing sets one and
the body takes the built-in default). Study Material and the Browser's
rows under a study read it. `edit_simulation_study`'s `materials` without
a body removes its override. Test: `cli.simulation_study_materials`.

```json
{"name": "Bracket", "body_materials": [{"body": "F1.b0", "name": "Body1",
  "material": "aluminum", "material_name": "Aluminum", "override": true,
  "own": "steel", "own_name": "Steel", "own_set": true}]}
```

## Simulation: the mesher's notes of a mesh

`simulation_mesh_body` also answers `notes`: the analysis mesher's notes
on the body's mesh, in words. A stage that stopped early is one. Another
says the remeshed surface was left out because it crossed itself, so the
surface was sized by splits and flips alone. `cli.mesher_reference`
(`tools/cli/mesher-reference-body.cmake`) prints them, with the volume
difference, node distance, straightened edges, unsnapped nodes and lost
faces, on each body's line and in its `results.tsv`.

`worst_elements` lists the three elements with the lowest radius ratio in
the finished mesh, the worst first, then the one with the dihedral angle
nearest 0° or 180° when it is none of them: `radius_ratio`, `min_dihedral`
and `max_dihedral` (degrees), `shortest_edge` and `longest_edge` (mm),
`corners` (what each of the four lies on: `inside` the body, one
face by its surface's kind, `plane`, `cylinder`, `cone`, `sphere`, `torus`
or `free-form`, the `edge` between two faces, or a `corner` of three or
more), `at` (where each corner is, mm), `off` (how far each lies off the
exact surface or curve it belongs on, mm; 0 on a free-form face, where that
is not measured), and how many of its six edges run inside the body (`edges_inside`),
inside one face (`edges_on_face`) and between two (`edges_between_faces`),
with those kept straighter than their face for their elements' validity
(`edges_kept_straight`). `poor_elements` counts the elements with a radius
ratio under 0.3 by the places their corners lie at (`corners`, in
alphabetical order), the five most frequent: `elements`, and `needles`,
those whose shortest edge is under a fifth of the longest. The same script
prints them as each body's `worst elements:` and `poor elements:` lines.

```json
{"body": "Body1", "volume_difference": -0.0012, "node_distance": 0.004,
 "straightened": 0, "unsnapped": 0, "missing_faces": 0, "notes": [],
 "worst_elements": [{"radius_ratio": 0.31, "min_dihedral": 17.4,
  "max_dihedral": 148.2, "shortest_edge": 0.8, "longest_edge": 2.1,
  "corners": ["corner", "edge", "cylinder", "inside"],
  "at": [[0, 0, 0], [2, 0, 0], [1, 1.5, 0.4], [1, 0.6, 1]],
  "off": [0, 0, 0.03, 0], "edges_inside": 3,
  "edges_on_face": 1, "edges_between_faces": 2, "edges_kept_straight": 0}],
 "poor_elements": [{"corners": ["edge", "edge", "edge", "inside"],
  "elements": 12, "needles": 9}]}
```

## Simulation: heat loads on whole bodies

A `convection` or `radiation` thermal condition also takes `bodies`:
whole bodies by uid, each one of the study's bodies. A body stands for
all its outer faces, in every placement the study has it in. The
condition keeps the body, not a list of faces, so it follows the body's
faces when the model changes. Where a bonded contact that is not
suppressed covers a face, on either side, the condition does not act:
only the area outside the contacts loses or takes heat, whether the faces
are named or a body's. A body whose only convection or radiation is inside
a joint has no temperature determined by it. `faces` and `bodies` can be
given together,
and a face both names counts once. One of the two must name something:
"Heat: Air: it names no face or body". A `heat_flux` still takes faces
only, and a `temperature` faces, edges or vertices; neither names bodies
("only a heat generation, a convection or a radiation names bodies").

```json
{"name": "Air", "type": "radiation", "bodies": ["F1.b0"],
 "emissivity": 0.8, "ambient": 20.0}
```

In the app, the Faces field of Convection and Radiation also takes a
body. The Convection panel starts at a `coefficient` of 5 W/(m²·K), still
air on most parts; a command always gives its own.

## Simulation: print strength

A study of `kind` `print_strength` is a linear static analysis of a part
as it is printed by fused filament: walls along its sides, solid layers
under its top and over its bottom faces, and infill inside, each element
with its own material. Its supports, loads, contacts (bonded only), mesh
and solver settings are a static study's; bolts, idealisations and mesh
convergence are not taken.

Its print values come from the first body's print settings (the
`print_settings` levels: body, occurrence, component, plate, the
design's): `layer_height`, `extrusion_width` (a percentage of the
nozzle's diameter turned into mm; 0, automatic, gives none),
`perimeters`, `top_solid_layers`, `bottom_solid_layers`, `fill_density`
and `fill_pattern`. The build direction is up from the bed of the body's
print orientation (`set_print_orientation`), in the design's axes, else
+Z. Every body of the study takes them; a body whose own values differ
from them keeps the study from being solved, and the check names it. The
study's own `print` part sets any of them instead:

```json
{"cmd": "add_simulation_study", "kind": "print_strength", "bodies": ["F1.b0"],
 "print": {"layer_height": 0.2, "infill_density": 30, "infill_pattern": "gyroid",
           "build_direction": [0, 0, 1], "shear_strength_z": 15}}
```

`print` holds `layer_height` and `line_width` (mm), `wall_loops`,
`top_layers` and `bottom_layers` (whole numbers), `infill_density` (%,
0 to 100), `infill_pattern` (a print settings name), `build_direction`
(any length) and `shear_strength_z` (MPa, the shear strength along the
layers; left out, an uncalibrated estimate of 0.6 times the tensile strength
across them). In
`edit_simulation_study` the whole object replaces the study's, and `{}`
takes every value from the print settings again. Another kind refuses
it ("only a print strength study takes print values"). The material is
the filament chosen in the body's print settings, else the body's own;
a study material overrides both.

The `simulation_print` query gives each value as `{value, from, body}`,
`from` `study`, `body`, `orientation`, `default` or `missing`, `body` the
value without the study's own; also `shear_strength_z`, the `materials`,
what is `missing` in words and the print's `estimate` with these values
(`mass` g, `filament_length` m, `filament_volume` and `volume` mm³, as
`print_estimate`'s, and `print_time` s). The print time is the extrusion's:
one wall loop at `external_perimeter_speed`, the others at
`perimeter_speed`, the infill at `infill_speed` (at 100 % at
`solid_infill_speed`), each held down by `filament_max_volumetric_speed`;
travel, acceleration, cooling, supports and heating are not in it, so a
print takes longer. It is null while a speed it needs is not given:

```json
{"query": "simulation_print", "study": "PrintStrength1"}
→ {"study": "PrintStrength1",
   "values": {"layer_height": {"value": 0.2, "from": "body", "body": 0.2}, …,
              "build_direction": {"value": [0, 0, 1], "from": "default", "body": [0, 0, 1]}},
   "shear_strength_z": {"value": 17.64, "from": "material", "body": 17.64},
   "materials": [{"id": "3dprinting/petg/default", "name": "PETG"}],
   "missing": [], "estimate": {"mass": 12.4, "filament_length": 4.1, "print_time": 2650, …}}
```

Check names what is missing: a print value nothing gives ("the print
settings give no layer height: set it in Print Settings"), and a
material value a printed part needs: Young's modulus, Young's modulus
across the layers (`youngs_modulus_z`), Poisson's ratio, the tensile
strength and the tensile strength across the layers
(`tensile_strength_z`), "tensile strength across the layers not given for
PLA". The strength along the layers is the material's
`tensile_strength_xy`, from printed specimens, else its
`tensile_strength`, the raw plastic's, which is 20 to 40 % higher. The
printing materials PLA, PETG, ABS and ASA give the strengths along and
across the layers and the modulus across them from named filament data
sheets (`core/model-leaves/data/tensile_strength_xy.json`,
`tensile_strength_z.json`, `youngs_modulus_z.json`,
[the values](../../../../docs/material-values.md)) and have every value a
printed part needs; HIPS, nylon and polycarbonate have no values across
the layers.

The method (`mitcad_fea::printed` names its sources):

- each element's covered fraction of the shell: the share of its volume
  within the walls' thickness of the faces they make the shell of, `f_w`,
  and within the skins' of the others, `f_s`, joined as `1 − (1 −
  f_w)(1 − f_s)` in each of 64 pieces of it. The walls are `line_width +
  (wall_loops − 1) (line_width − layer_height (1 − π/4))` thick in the
  layers' plane, their lines overlapped as a slicer spaces them, and the
  skins `layers × layer_height` along the build direction, so that on a face
  at the angle `θ` from level the shell is the thicker of `walls · sin θ` and
  `skins · cos θ`;
- the shell is the solid material, transversely isotropic about the
  build direction (Young's modulus along and across the layers, the
  shear modulus across them by Saint-Venant's approximation); the infill
  that solid scaled by `c · ρⁿ` (Gibson and Ashby: gyroid c 1, n 1.5; cubic
  n 1.8; triangles and stars n 2; the patterns with a weak direction by that
  direction's walls in bending: grid, rectilinear and line `ρ³ / 4`,
  honeycomb `1.5 ρ³`; concentric, aligned rectilinear, the spirals,
  support cubic and lightning nothing; any other as grid), at most `ρ / (2 − ρ)`,
  the stiffest an isotropic infill can be (Hashin and Shtrikman); an
  element partly in
  the shell takes the volume blend `f · shell + (1 − f) · infill`, and
  its relative strength `rel = f + (1 − f) · s(ρ)`, `s` the
  infill's strength beside the solid's: gyroid `0.25 ρ^1.5`, from tests of
  sliced and printed infill, cubic, triangles and stars `0.3 ρ^1.5`, an
  open foam's, grid `ρ² / 4`, honeycomb `ρ² / 2`; from 70 % on they rise to
  1 at 100 %, where every pattern is solid;
- two safety factors at each node from its averaged stress and its
  elements' mean `rel`, each at most 10: the material's `σ_t ·
  rel / σ_vM`, and the layer adhesion's from `(⟨σ_zz⟩₊ / (σ_t,z ·
  lay))² + (τ / (τ_z · lay))² = 1 / SF²` with the stresses in the build
  direction's frame; the part's is the lower. `lay` is the strength of a
  level section, `f_w + (1 − f_w) · s_z(ρ)`: the top and bottom layers lie
  over the infill and do not relieve it (elements wholly in them do not
  count where others meet them); `s_z` is `s`, and `ρ²` for grid,
  rectilinear, line and honeycomb. The material's is also no more than
  `σ_t · lay / √(σ_zz² + 3 τ²)` where `lay` is below `rel`.

`simulation_field` shows them as `material_safety`, `layer_safety` and
`print_safety` (no unit). `simulation_results` has `analysis`
`print_strength` and `printed`: `min_material_safety`,
`min_layer_safety` and `min_safety` (each `{value, at, load_case}`),
`mass` (g: each element's volume times its solid share, the shell full
and the rest at the infill density, times the density), the
`build_direction`, the `infill_density` and whether the
pattern has laws of its own (`infill_pattern_calibrated`; else it is
counted as grid), and `coarse_mesh`, true when less than half of the
shell's volume is in elements that lie wholly in it: the deflection and the
stresses beside the shell are then rough. `notes` says in words what the
numbers assume: a short load at room temperature, an infill as stiff and
strong as the literature's laws say, layers as strong as one maker's good
prints, and the coarse mesh.
`simulation_studies` gives a solved study's `printed_results` (the same
minima, `current`). The results cache keeps the printed part (formats
11, 12 and 15).

Limits: linear and advisory; no residual
stresses, warping, porosity, seams or print defects; the walls and
skins found by distance, not by the slicer's paths; the infill an
effective solid, not its cells; mass and gravity loads: the solve's
gravity takes the solid density.

## Simulation: an optimized infill

A print strength study with an `infill` part looks for the wall loops and
the infill density by place that make the printed part stiffest for its
loads at the mass it has with the study's own print values, and gives the
density as printable zones.

```json
{"cmd": "edit_simulation_study", "name": "PrintStrength1",
 "infill": {"target": 20, "levels": 3, "floor": 10, "cap": 70,
            "member_size": 0.9, "wall_loops": [2, 4]}}
{"cmd": "solve_simulation_study", "name": "PrintStrength1"}
{"cmd": "use_simulation_infill", "name": "PrintStrength1"}
```

| `infill` field | Value | Left out |
|---|---|---|
| `target` | the interior's mean density with the study's own wall loops, %; with the shell it is the mass budget; or `lightest` ("Simulation: the lightest shape and print" below) | the study's infill density |
| `levels` | the densities the zones are printed in, 2 to 5 | 3 |
| `floor`, `cap` | the lowest and highest density, % | 10 and 70 |
| `member_size` | the smallest member, mm: the filter's radius and the smallest zone follow it | twice the line width |
| `wall_loops` | `[from, to]`, the counts tried, at most 20; the same number twice keeps it | the study's count to twice it |
| `voxel_size` | the grid's voxel side, mm | about 60 000 voxels in the body's box |
| `max_iterations` | design iterations per count, 1 to 1000 | 100 |

In `add_simulation_study` and `edit_simulation_study` `infill` replaces
the whole part; `true` takes the defaults (or keeps the settings it has),
`false` turns it off. Another kind of study refuses it. Check and Solve
refuse in words: more than one body, a gravity load ("an infill
optimization takes no gravity, as the part's weight changes with its
infill") or a rotation, supports that move, a target outside `floor` to `cap`, and at the
solve a part whose shell leaves no interior or is heavier than the budget
at every count.

**The method** (`mitcad_fea::topology::infill` names its sources):

- the compliance summed over the load cases is made least for the target
  mean density of the interior; each interior voxel's density is a
  variable from `floor` to `cap`, its stiffness the pattern's `c ρⁿ` with no
  artificial penalty, the shell solid;
- a linear density filter of radius `member_size / 2`, 1.6 to 8 voxels,
  and the optimality criteria update (O. Sigmund, "A 99
  line topology optimization code written in Matlab", 2001, with its move
  limit 0.2 and end at a change of 0.01);
- the density in `levels`: the lowest at the floor, the others the k-means
  of the stiffnesses weighted by strain energy, assigned within
  the mass budget; pieces smaller than a ball of `member_size` go to the
  level below;
- each level's blurred indicator's surface, smoothed, nested from the
  lowest density to the highest.

**The wall loops** are MitCad's own search around it. The budget is the
whole part's mass, shell included. Each count of the range is optimized
with the mass its shell leaves; the stiffest is taken. A count whose shell
leaves no interior, or weighs more than the budget with the infill at the
floor, is left out and says so. There are no wall loops by region.

Each count and the uniform infill of the same mass are then analysed as
printed on the study's mesh for their two safety factors, and the chosen
print's analysis is the study's results.

**Progress and cancel.** While it runs, the solve's progress has `infill`:
`{"wall_loops", "done", "counts", "iteration", "compliance"}`. Cancelled
after its first count, the search keeps the best count so far with
`stopped` true; those results are current, and Solve searches again.

**Results.** `simulation_results` has them in `printed.optimised`
(densities in %, shares 0 to 1), and `printed.zoned` says whether the
infill changes by place:

```json
{"wall_loops": 3, "stopped": false, "mean_density": 16.2,
 "zones": [{"density": 10, "share": 0.61}, {"density": 24.1, "share": 0.27},
           {"density": 58.3, "share": 0.12}],
 "budget": 12.4, "mass": 12.4, "compliance": 3.1, "stiffness_gain": 0.18,
 "tried": [{"wall_loops": 2, "outcome": "solved", "chosen": false, "mean_density": 20,
            "mass": 12.4, "compliance": 3.3, "stiffness": 1.11, "iterations": 41,
            "min_material_safety": 2.0, "min_layer_safety": 1.5},
           {"wall_loops": 6, "outcome": "too_heavy", "mass": 13.1}],
 "uniform": {"wall_loops": 2, "density": 20, "mass": 12.4, "compliance": 3.66,
             "min_material_safety": 1.9, "min_layer_safety": 1.6},
 "lower_safety": ["layer"], "notes": ["…"],
 "estimate": {"zones": {"mass": 12.9, "filament_length": 4.2}, "uniform": {"mass": 12.9}}}
```

(The numbers show the form only.) `outcome` is `solved`, `no_interior` or
`too_heavy`; `stiffness` is the uniform infill's compliance over the
count's (above 1: stiffer), `stiffness_gain` the chosen one's less 1.
`lower_safety` names the safety factors that are lower than the uniform
infill's, each also in words in `notes`: the optimization makes the part
stiffer, not stronger. `estimate` is `simulation_print`'s (its mass,
filament and `print_time`)
with the zones and with the uniform infill; it counts the
shell by area and is not the voxels' `mass`. `history`, `member_size`,
`filter_radius` and `voxel_size` tell how it was found.

`simulation_field` shows the zones as `infill_zones` and the density
before the levels as `infill_density`, in %; both answers list the
`zones`. The report adds an Optimized infill part, and the results cache
keeps it all (format 12).

**`use_simulation_infill`** writes the result into the design in one undo
step: an [Infill Zones](printing.md#infill-zones-infill_zones) feature on
the body (the body's own one is replaced), the chosen wall loops and the
study's own print values into the body's print settings, and the study's own
wall loops kept in the study, so that its results stay current (they follow
the print the study solves with, whether the study or the body's print
settings give a value). It answers
`{feature, feature_name, replaced, body, wall_loops, zones: [{density,
share, triangles}]}`, and refuses in words results that are not there or
not of the design as it is.

`simulation_print` lists the body's Infill Zones that count as
`infill_zones` (its `estimate` counts them) and gives `optimised_estimate`
as above. A study without an `infill` part and without an infill density of
its own analyses the body with its Infill Zones; the density then comes
`from` `zones`, their mean.

Limits: linear analysis, so the zones are estimates; one body; no gravity
and no rotation; the optimization takes the plastic as isotropic, the
safety factors' analysis does not; the zones are as coarse as the voxels,
and their meshes are smoothed: a zone a few voxels wide comes out smaller than
its `share` (one of four voxels about half), so the slicer prints less of it.

Tests: `core/fea/src/topology/infill_tests.rs` and
`core/fea/tests/topology/infill.rs` (the method),
`core/model-tests/print/src/infill_zones_6068_tests.rs` (results, use,
refusals), `ui-simulate-optimize-infill` (the real kernel).

## Simulation: propeller performance

A study of the kind `propeller` gives the thrust, the torque and the shaft
power of a modelled open propeller in air, standing still and in flight, at
a rotation speed. MitCad finds the blades on the study's bodies itself:
their number, the axis, the direction of rotation, and the chord, the twist
and the section at each radius. The bodies may be solids or meshes, the hub
and the blades one body or several. It needs no material, support, load or
mesh.

```json
{"cmd": "add_simulation_study", "kind": "propeller", "bodies": ["Propeller"],
 "propeller": {"rotation_speed": 6000, "flight_speed": 8}}
```

`propeller` is the operating point and what may be set right about the
blades found; the whole object replaces the study's in
`edit_simulation_study`. A study of another kind refuses it (`Bracket: only a
propeller study takes a propeller's operating point`).

| Field | Meaning | When left out |
|---|---|---|
| `rotation_speed` | rpm, up to 200,000 | 0: not set; Check says so |
| `flight_speed` | the speed along the axis, m/s, up to 240 | 0: standing still |
| `height` | above the sea, m (−500 to 20,000) | 0 |
| `temperature` | the air's there, °C (−90 to 60) | 15 |
| `axis` | `{origin, direction}` in the design's coordinates (mm) | found: a round face's axis through the bodies' center, else a principal axis of their volume |
| `reverse` | it turns the other way than the blades' edges tell | false |
| `blade_start` | where the blades begin, mm from the axis | found: the first radius where only separate blades are left |

`simulation_blade` gives the blades found, before any solve:

```json
{"query": "simulation_blade", "study": "Propeller1"}
→ {"study": "Propeller1", "blades": 2, "diameter": 254.6, "blade_start": 14.0,
   "rotation": "clockwise", "axis": {"origin": [0, 0, 0], "direction": [1, 0, 0]},
   "thrust_direction": [1, 0, 0],
   "stations": [{"radius": 14.6, "chord": 16.7, "twist": 59.9, "thickness": 0.13,
                 "camber": 0.048, "zero_lift": -5.3, "outline": [[1, 0.015], …],
                 "section": [[-3.1, 6.9, 12.9], …]}, …],
   "notes": []}
```

`rotation` is seen from behind, looking the way the propeller pulls. `chord`
is in mm, `twist` in degrees to the plane of rotation, `thickness` and
`camber` are shares of the chord, `zero_lift` the angle of attack without
lift (degrees), `outline` the section with its chord from 0 to 1 and
`section` the same points where they lie on the first blade (mm, the
design's coordinates). The edge nearer a section's thickest part leads; a bent
plate, as thick all along, pulls to the side it is bent to, and its edge on that
side leads. A flat plate leads with its round edge where the other one is cut off
square.
`notes` say in words what to check: a rear edge over half as thick as the front
one among them. What is no
propeller is refused in words: no separate blades around the axis (`pick the
axis the propeller turns about`), blades that are not alike or not evenly
spaced, a ring that closes their tips, a body that is not closed.

`solve_simulation_study` calculates it (with `cache` and `report`; it has no
mesh to write with `vtk`), `simulation_check` names a rotation speed not set
and bodies that are gone, and `simulation_results` gives:

- `thrust` (N), `torque` (N·m) and `power` (W); in flight `efficiency` (0 to
  1), standing still `figure_of_merit` (the other is null); the coefficients
  `ct` = T/(ρ n² D⁴) and `cp` = P/(ρ n³ D⁵) and the `advance_ratio` V/(n D);
- `tip_mach`, `reynolds` (at 75 % of the radius) and `stalled` (the share of
  the blades' length whose air has separated);
- `rotation_speed`, `flight_speed` and `air` (`density` kg/m³, `viscosity`
  Pa·s, `speed_of_sound` m/s);
- `blades`, `diameter`, `blade_start`, `rotation`, `axis`,
  `thrust_direction` and `notes`, as `simulation_blade` gives them;
- `stations`: 50 rings of a blade, each with its `from`, `to` and `radius`
  (mm), `thrust_per_length` and `drag_per_length` (N/m of one blade, along
  the axis and against the rotation), `angle_of_attack` (degrees),
  `reynolds` and `stalled`;
- `curve`: 40 rows from standing still to the speed where the thrust ends,
  each `flight_speed`, `advance_ratio`, `thrust`, `torque`, `power`, `ct`,
  `cp`, `efficiency`; `end_speed` is that speed, null when the blade tips
  reach the method's limit first;
- `warnings`, what makes these numbers less sure (much of the blade stalled,
  a low Reynolds number, a propeller that brakes), and `limits`, what the
  method leaves out, in words.

`simulation_field` colors the bodies by `thrust_per_length` (the default) or
`angle_of_attack`, 0 in the hub. `simulation_studies` gives a solved study's
`propeller_results` (`thrust`, `torque`, `power`, `current`). The results
folder keeps them in `<key>.propeller.json`, counted and cleared with the
other results; the key follows the shapes, their places and the operating
point, not the study's name or the materials.

**Strength.** Two loads of the other kinds belong to a body that turns:

```json
{"cmd": "add_simulation_study", "name": "Root", "bodies": ["Propeller"],
 "supports": [{"name": "Hub", "faces": ["F1:side(c1)"], "type": "fixed"}],
 "loads": [{"name": "Air", "type": "propeller", "study": "Propeller1"},
           {"name": "Spin", "type": "rotation", "speed": 6000,
            "axis": {"origin": [0, 0, 0], "direction": [1, 0, 0]}}]}
```

- `propeller`: what the air does to the blades at the operating point of the
  propeller study `study` names, on the bodies the two studies share: each
  ring's force at its quarter chord and its moment, spread over the blade's
  faces there, their sum kept on any mesh. The propeller study is calculated
  first when it is not, and a change of it makes these results out of date.
  One blade may be analyzed alone; it carries its own load.
- `rotation`: the centrifugal force `ρ ω² r` of every body turning about
  `axis` at `speed` (rpm). The materials need their density.

Neither names faces or takes a coordinate system. Studies with beams or
shells and topology studies refuse both; an optimized infill refuses
`rotation`, as the part's weight changes with its infill.

**Method.** Blade element momentum theory: at each radius one equation in the
inflow angle, with the losses at tip and hub, solved in a bracket, standing
still as in flight. Each section's lift and drag over every angle come from
its own outline (thin airfoil theory, a drag and a highest lift fitted to
wind tunnel tests of airfoils, a flat plate's past stall), with the delay of
stall by the rotation and the air's compressibility. The sources and what it
is held against are in `core/propeller/README.md` and
`core/airfoil/README.md`.

Limits, also in `limits`: an estimate for an open propeller with the wind
straight along its axis, thrust and shaft power mostly within 30 % of twelve
measured model propellers of 9 in, at some points about 35 % off, so leave a
margin when choosing a motor; blades swept back in their plane counted as
straight ones (thrust about 5 % too high with tips swept by 45 degrees); rigid
blades; nothing behind or in front of the
propeller; no ducts, propellers behind each other, wind from the side,
descent into the propeller's own wake, noise or water. Blade tips faster than
0.7 times the speed of sound are refused.

## Simulation: airflow

The kind `airflow` is **External Flow** in the app;
the kind, its queries and fields say `airflow` and `air` for every fluid. It puts
the study's bodies in a steady flow of air, water or another fluid and gives the drag, the lift, the side force and the flow around them. It needs no
material, support, load or mesh; `mitcad-flow` solves the fluid in cells
([its README](../../../flow/README.md)). Without a name it is `ExternalFlow1`,
`ExternalFlow2`, …; a design's `Airflow1` keeps its name.

`add_simulation_study` and `edit_simulation_study` take `airflow`, the incoming
flow; the whole object replaces the study's, and a value left out takes its default:

| Field | Meaning | Default |
|---|---|---|
| `direction` | where the flow goes to, in the design; any length | `[1, 0, 0]` |
| `speed` | m/s; at most 0.3 times the speed of sound | 10 |
| `fluid` | `"air"`, `"water"` or `{"density", "viscosity"}` (kg/m³, Pa·s) | `"air"` |
| `temperature` | °C, at `height`; it does not follow the height (the standard atmosphere has −4.5 °C at 3000 m) | 15 |
| `height` | above the sea, m; thins the air | 0 |
| `ground` | the gap from the bodies down to a ground that moves with the flow, mm | none |
| `detail` | `quick`, `normal`, `fine`: 40, 64 or 100 cells across the bodies' middle dimension | `normal` |
| `cell_size` | the cells at the bodies, mm, in place of `detail` | none |

```json
{"cmd": "add_simulation_study", "kind": "airflow", "bodies": ["Body1"],
 "airflow": {"direction": [1, 0, 0], "speed": 15, "ground": 40}}
```

An incoming flow on another kind of study is refused, and changing the kind drops it. A
fluid given by its numbers takes the speed of sound of air (under 50 kg/m³) or
of water.

**What it will take.** `simulation_airflow_estimate` `{study, gpu, airflow}`
lays the cells out without solving, with `airflow` for that flow in place of
the study's (the study stays as it is): `cells`, `cell_size` (mm), `cells_across`, `memory`
(bytes), `reynolds`, `mach`, `frontal_area` (mm²), `reference_length` (mm, the
bodies' middle dimension), `device`, `seconds` (the longest solve, from the
last one on the same kind of device since MitCad was started; null before
one), `checked`, `warning` and `limits` (what every such study leaves out, in
words). It refuses in words what the solver cannot take:
a body that does not enclose a volume, cells too large or too small, a gap to
the ground under two cells.

**Solving.** `solve_simulation_study` as for the other kinds, without
`load_case`. `gpu` false keeps it on the CPU. The first 30 body lengths of the
flow's travel are dropped, then the force is averaged over windows of 10; the
solve ends when two windows agree within 1 %, at the latest after 60 lengths, or
90 when the wake swings too slowly to tell how often or still grows.
Stopping it keeps what there is once the flow has travelled 5 lengths; the
study is then solved again on the next Solve. While a prepared solve runs, the
queries below answer with the flow so far (`ended` `running`), and its progress
has `airflow`: `travel` (body lengths), `seconds_left` (at most) and `drag`.
`vtk` names a `.vtm` file; every box of cells (`.vti`) and the bodies' surface
(`.vtp`) are written beside it and listed in `vtk_files`. The results folder
keeps `<key>.airflow` files, which `simulation_cache` and
`clear_simulation_cache` count and remove with the others.

**Results.** `simulation_results` has `analysis` `airflow` and `airflow`:

- `drag`, `lift`, `side` (N; along the flow, up and to its side), `force` (N)
  and `moment` (N·mm, about `moment_at`) in the design's axes, `axes` (the
  flow's, the side's and up), all means over time;
- `largest_across` (N): the largest force across the flow at a moment of the same
  time. A wake that sheds vortices swings it about a mean that can be zero;
- `drag_coefficient`, `lift_coefficient`, `side_coefficient` on `frontal_area`,
  `reynolds` on `reference_length`, `mach`, `speed`, `density`, `viscosity`;
- `checked`: whether the drag lies where the solver is held to published
  values, within about 10 % (a Reynolds number from 20 to 100 and at most the
  square of `cells_across`) and the cells resolve every body (at least 8 across each, and
  no more than a twentieth of its surface on walls under 5); else `warning`:
  "Not checked at this speed and size. The real drag can be very different.", or
  that the named body is only a few cells thick;
- `spread` (the difference between the drag of the windows that agree, or of
  the last two, over the mean), `settled`, `ended`
  (`settled`, `longest`, `stopped`, `running`), `travel`;
- `shedding_frequency` (Hz) and `strouhal` when the wake sheds vortices;
  `swings` when the force across the flow swings and the solve could not tell
  how often (then a warning says so);
- `history` (`time` in s, `drag`, `side`, `lift`), `cells`, `cell_size`,
  `device`, `seconds`, and `limits`, what every such study leaves out, in words.

Beside `airflow`, `warnings` (the `warning`, when there is one, and that the
wake swings too slowly to tell how often) and `limits` as the other flow
studies give them.

With `at`, `probe` has the flow's `velocity` (m/s), `air_speed`, `pressure` (Pa
over the still fluid's) and `pressure_coefficient`, or `outside` in a body.

**Pictures.** `simulation_field` takes the quantities `pressure` (Pa, the
default), `pressure_coefficient` and `air_speed` (m/s): the bodies' surface,
each point valued by the flow one cell off it (`unresolved` counts the points in
gaps the cells do not see, valued by those around them). `section` adds a plane
through the flow after the surface, from the triangle `section.from_triangle`
on. `probes` lie in the fluid. `moment` is `mean` (the default) or `last`, the
solve's last moment.

`simulation_flow_lines` `{study, count, from, moment}` gives `lines`, each with
`points` (three numbers each), `speeds` (m/s) and `times` (s, from its first
point). They start spread ahead of the bodies, or with `from` around that point,
up and down the flow; `count` is 60 unless given, at most 2000.

`simulation_vortices` `{study, strength, moment}` gives the surfaces around the
vortices (`points`, `triangles`, `values`: the flow's speed), where the Q
criterion times the reference length squared over the speed squared is at least
`strength` (1 unless given; `moment` `last` unless given).

```json
{"query": "simulation_flow_lines", "study": "ExternalFlow1", "count": 40}
```

**Limits**, also in the results and the report: the fluid has one density; the
bodies stand still and stiff in a steady flow; the forces are means over time,
about which they can swing; the surfaces are smooth and the
oncoming flow has no turbulence; walls and gaps thinner than two or three cells
are not seen as they are; the drag is compared with published values only for a
ball and round bars at Reynolds numbers from 20 to 100; a wing's lift and stall at flying speeds belong to an aircraft study; the flow
inside a pipe, a valve or a manifold (there is no inlet or outlet) and a water
surface with its waves (a boat's hull) are not solved.

Tests: `core.flow` (exact flows and published cases), `core.flow_gpu` (the GPU
against the CPU), `core.model` (`simulation::airflow_tests`),
`core.model.analysis` (`airflow_study_tests`), `cli.simulation_airflow`,
`cli.simulation_airflow_sheds` (a short bar whose wake sheds, a whole study).

## Simulation: pump performance

A study of `kind` `pump` estimates what a modelled centrifugal pump
impeller does in a casing: its best flow, the head, shaft
power and efficiency there, the suction head it needs, and the curves of
all of them over the flow. It reads the impeller off the study's bodies
and calculates along the mean streamline; it has no mesh, and its bodies
need no materials, supports or loads. A solve takes well under a second.

```json
{"cmd": "add_simulation_study", "kind": "pump", "bodies": ["Impeller"],
 "pump": {"rotation_speed": 2950, "liquid": {"type": "water", "temperature": 20},
          "ring_gap": 0.25, "roughness": 0.05, "throat_area": 642}}
```

| Field of `pump` | What it holds |
|---|---|
| `rotation_speed` | rpm, up to 100 000; left out or 0, Check says that it is not set |
| `liquid` | `{"type": "water", "temperature": 20}` (°C, 0 to 100; the default) or `{"type": "other", "density": 0.877, "viscosity": 45}` (g/cm³ and mm²/s, at most 255 mm²/s) |
| `ring_gap` | the gap of the wear ring at the suction opening, mm (0.25) |
| `roughness` | the equivalent sand roughness of the walls, mm (0.05, a smooth wall; a painted casting about 0.1, raw cast iron 0.25) |
| `throat_area` | the smallest section of the casing's volute, mm²: the best flow is the most efficient one in that casing; left out, a casing that suits the impeller is assumed |
| `axis` | `{"origin", "direction"}` in the design's coordinates, mm; left out, the axis is found from the bodies' round faces and their volume |

In `edit_simulation_study` the whole object replaces the study's. Another
kind refuses it ("only a pump study takes a pump's operating point").

The `simulation_impeller` query gives the impeller as it is read off the
bodies, before any solve; it is refused in words when none is found (no
blades, blades that differ or are unevenly spaced, splitter blades,
blades bent forward):

```json
{"query": "simulation_impeller", "study": "Pump1"}
→ {"study": "Pump1",
   "impeller": {"axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]}, "suction": [0, 0, 1],
     "blades": 5, "rotation": "clockwise", "shroud": "closed",
     "inlet": {"diameter": 62, "width": 16, "angle": 25, "thickness": 5},
     "outlet": {"diameter": 213, "width": 7.5, "angle": 30, "thickness": 5},
     "inlet_edge": [62, 62], "blade_length": 159, "eye_diameter": 63, "hub_diameter": 0,
     "ring_diameter": 75, "notes": []},
   "units": {"length": "mm", "angle": "°"}}
```

`suction` points out of the suction opening; `rotation` is seen from
there (null when the blades stand too straight to tell it); `shroud` is
`closed` or `open`; blade angles are measured from the circumference;
`inlet_edge` is the least and the largest diameter of the blades' inlet
edge; `notes` tell in words what to check, such as a wear ring that was
not found.

`solve_simulation_study` and `simulation_results` give `analysis`
`pump` with:

- `best`: `flow` with its range `flow_low` to `flow_high` (m³/h), `head`
  (m), `pressure_rise` (bar), `shaft_power` (W), `efficiency` (%),
  `torque` (N·m) and `specific_speed` (rpm, m³/s and m);
- `npsh`: `low` and `high`, the suction head at which the head has
  dropped by 3 % (m);
- `losses` at the best point: `blade_head`, the head the blades give,
  and what it loses in `impeller_friction`, `incidence`, `mixing`,
  `volute` and `nozzle` (m); `leakage` through the wear ring (m³/h) and
  `disk_friction` with the seals and bearings (W);
- `inlet` and `outlet`: the liquid at a blade's ends, for arrows in the
  view: the point `at` (mm), `blade_speed` and `blade_angle`, and the
  liquid's speed (m/s), angle and vector relative to the blade
  (`relative_speed`, `relative_angle`, `relative`) and seen from the
  casing (`absolute_speed`, `absolute_angle`, `absolute`); vectors in the
  design's axes; and the `slip_factor`;
- `casing`: `from` `assumed` or `given`, and its `throat_area` (mm²);
- `curve`: 31 rows of `flow`, `head`, `shaft_power`, `efficiency`,
  `npsh_low` and `npsh_high` from half to 1.25 times the best flow;
- `impeller`, `rotation_speed`, `density` and `viscosity` as they were
  used, `units`, `warnings` (what makes these numbers less sure: an
  assumed casing, no shroud, a thick liquid, an efficiency that still
  grows at the curve's end) and `limits`, the method's own, in words.

`simulation_studies` gives a solved study's `pump_results` (`flow`,
`head`, `shaft_power`, `efficiency`, `current`). `simulation_report`
holds the settings, the best point, the impeller, the losses, the curves
and the limits. A pump study has no load cases, no VTK file, no
`simulation_field` and nothing to probe; each is refused in words. The
results folder keeps its results as `<key>.pump.json`; the key follows
the `pump` object and the bodies' shapes and places, not the study's
name or materials.

The method with its sources, the measured pumps it was compared with and
the deviations found are in `core/pump/README.md`. Code: `core/pump/`,
`core/model/src/simulation/pump.rs`,
`core/model/src/document/simulation_pump.rs`,
`core/model-api/src/simulation_pump.rs`. Tests: `core.pump`,
`core/model/src/simulation/pump_tests.rs`, `cli.simulation_pump`.

## Simulation: aerodynamics of an aircraft

A study of the kind `aerodynamics`, called **Aircraft** in the app, tells how a
modelled fixed-wing model aircraft flies: the stall speed and where the wing stalls first, level
flight and the glide by speed, the neutral point and the stability margin,
the curves by angle of attack, the control surfaces' effect, and the lift
along the span. MitCad reads the wing, the tail and the fin off the study's
bodies itself: span, chord, twist, sweep, dihedral and the section at each
place. The bodies may be solids or meshes, hollow or with ribs inside: only
their outside counts. It needs no support, load or mesh; the materials give
the mass.

```json
{"cmd": "add_simulation_study", "kind": "aerodynamics", "bodies": ["Battery"],
 "aerodynamics": {
   "surfaces": [{"name": "Wing", "role": "wing", "bodies": ["Wing"]},
                {"name": "Tailplane", "role": "tailplane", "bodies": ["Tail"]},
                {"name": "Fin", "role": "fin", "bodies": ["Fin"]}],
   "controls": [{"name": "Elevator", "kind": "elevator", "surface": "Tailplane", "bodies": ["Elevator"]},
                {"name": "Ailerons", "kind": "aileron", "surface": "Wing",
                 "from": 0.55, "to": 0.95, "hinge": 0.75}],
   "fuselage": ["Fuselage"], "speed": 9}}
```

A body is given by its uid or name, or as `{body, occurrence}`. One that
`aerodynamics` names and the study does not have joins the study; the
study's other bodies (a battery, a motor) count in the mass only. The whole
object replaces the study's in `edit_simulation_study`. A study of another
kind refuses it.

| Field | Meaning | When left out |
|---|---|---|
| `surfaces` | each `name`, `role` (`wing`, `tailplane`, `fin`) and `bodies`, without its control surfaces, or `wing` | no wing: Check says so |
| `surfaces[].wing` | the Wing or the Wing Structure it takes its shape from ([an aircraft linked to its wing](#linked-wings)); null: none | read off its `bodies` |
| `surfaces[].mirror` | only one half is modelled, the other is its mirror image (it counts in the mass too) | false |
| `surfaces[].stations` | values typed over the ones read: `at` from the root (0) to the tip (1), `chord` (mm), `twist` (degrees, nose up) | as read |
| `surfaces[].section` | a table of the section's `reynolds`, `angle` (degrees), `lift`, `drag` and `moment` coefficients; on a swept wing those of the section across the sweep | from the outlines by `section_source` |
| `surfaces[].section_source` | what gives the sections' coefficients from the outlines: `model`, a trained model, or `estimate`, formulas fitted to measured airfoils | `model` for a wing, `estimate` for a tailplane and a fin |
| `controls` | each `name`, `kind` (`elevator`, `aileron`, `rudder`, or `flap`: both sides go together, and neither the balance nor a pilot's stick moves it), its `surface`, and its `bodies` (one, or the left and the right one) or `from`, `to` and `hinge` | none, or those of the linked Wing Structure |
| `controls[].from`, `to`, `hinge` | its ends from the root (0) to the tip (1) and the hinge's place along the chord (0.3 to 0.98; 0: the whole section turns) | read off its bodies: the gap is the hinge |
| `fuselage` | its bodies | none: a warning says what is missing |
| `forward`, `up` | directions in the design's coordinates | found: the tail lies behind the wing, the fin stands up, else by the wing's section |
| `speed` | m/s, up to 100 | the flight with the highest lift-to-drag ratio |
| `height`, `temperature` | above the sea, m, and the air's there, °C | 0 and 15 |
| `mass` | the whole flying aircraft, kg; the bodies are counted heavier or lighter to match it | the bodies' by their materials, and the added masses |
| `center_of_gravity` | in the design's coordinates (mm) | from the masses |
| `added_masses` | what is not modelled: `name`, `mass` (kg), `at` (mm) | none |
| `rough_surface` | the skin is rough from the nose on, as a 3D printed one: more drag; the highest lift stays a smooth wing's, and `warnings` say that the real stall speed can be 10 to 20 % higher | false |
| `extra_drag_area` | the drag of a landing gear or wires as an area, mm² | 0 |
| `target_margin` | the stability margin wanted, by the mean chord (0 to 0.5), for the results' `balance_advice`; it changes no result and keeps them current | 0.1 |

`simulation_surfaces` gives the aircraft as read, before any solve:

```json
{"query": "simulation_surfaces", "study": "Aircraft1"}
→ {"study": "Aircraft1",
   "axes": {"forward": [-1, 0, 0], "right": [0, 1, 0], "up": [0, 0, 1], "origin": [0, 0, 0]},
   "surfaces": [{"name": "Wing", "role": "wing", "span": 1600, "area": 297131, "aspect_ratio": 8.62,
                 "mean_chord": 187.0, "sweep": 1.1, "dihedral": 5, "mirrored": true, "section_data": "model",
                 "stations": [{"at": 0, "leading_edge": [0, 0, 0], "chord": 200, "twist": 2,
                               "thickness": 0.1, "camber": 0.04, "outline": [[1, 0], …],
                               "typed": {"chord": false, "twist": false}}, …],
                 "linked": null, "notes": []}, …],
   "controls": [{"name": "Elevator", "kind": "elevator", "surface": "Tailplane",
                 "from": 0, "to": 1, "hinge": 0.7}, …],
   "fuselage": {"length": 900, "volume": 2540000, "fineness": 15},
   "mirrored_bodies": [],
   "balance": {"mass": 0.6, "center_of_gravity": [75, 0, 0], "inertia": [[…], …], "notes": []},
   "notes": []}
```

Lengths are in mm, areas in mm², angles in degrees; `thickness` and
`camber` are shares of the chord, `outline` the section with its chord from
0 to 1, `section_data` where the sections' coefficients come from (`table`,
`model` or `estimate`), `mirrored_bodies` the bodies (`body`, and
`occurrence` when the study names one) of the surfaces with `mirror`, which
the aircraft has a second time, mirrored in the plane through `axes.origin`
across `axes.right`, `inertia` in kg·m² about the center of gravity along aft, right and
up. `notes` say in words what to check. What is no wing is refused in words:
bodies that are not closed, pieces above each other, no thin trailing edge,
a direction of flight that cannot be told.

`solve_simulation_study` calculates it (with `cache` and `report`; it has no
mesh to write with `vtk`), `simulation_check` names a missing wing and
bodies that are gone, and `simulation_results` gives:

- `mass`, `center_of_gravity`, `inertia`, `density` (of the air), `speed`
  (the speed the stability, the curves by angle and the strips belong to),
  `reference` (the wing's `area`, `span` and mean `chord`) and `axes`;
- `stall`: `speed`, `lift` (the highest lift coefficient of the balanced
  aircraft), `angle`, `first` (where the wing stalls first, in words) and
  `elevator_ends` (the elevator's largest deflection, 25°, ends slow flight
  before the wing stalls);
- `level` (at `speed`) and `best_glide` (with the highest lift-to-drag
  ratio), and `speeds`, a row for each of up to 16 speeds: `speed`, `angle`,
  `elevator` (degrees, trailing edge down positive), `drag` (N: the thrust
  level flight needs), `lift_to_drag`, `sink_rate` and `glide_angle` without
  thrust, and `used`, the most any section uses of its highest lift;
- `neutral_point` (in the design), `ahead_of_neutral_point` (mm the center
  of gravity lies in front of it), `stability_margin` (the same by the mean
  chord), `stable`, `fuselage_margin` (what the fuselage takes from it) and
  `usual_center`, the foremost and the rearmost center of gravity that model
  aircraft usually fly well with (a margin of 15 and 5 %);
- `section_data`, for each `surface` the `source` of its sections'
  coefficients: `model`, `estimate` or `table`;
- `neutral_spread`, how far the neutral point is uncertain: the same flight
  with every section by the trained model (`by_model`) and with every one by
  the estimate (`by_estimate`), the `front` and the `rear` one of these and of
  `neutral_point` (all in the design), and how far these are `apart` (mm). Null
  when they lie within 3 % of the mean chord. Else `warnings` say so, and
  `usual_center` and `balance_advice` are counted from the `front` one, the
  safe side;
- `balance_advice`, what gives the study's `target_margin`:
  `center_of_gravity`, where it must be (in the design), and `aft`, how far
  toward the tail that is (mm; toward the nose negative); `move_mass`, the
  added mass to move, with its `name`, `mass`, `aft` (mm) and its place then,
  `to`: the one named battery, else the heaviest that stays between the
  fuselage's ends; `enough` (false when no single added mass is enough, null
  when nobody can tell: no added mass, or no fuselage); and all of it in
  words in `text`, with a `note` when it is counted from the front one of
  several neutral points. Null without a mass and when the results are not
  current;
- `angles`: by `angle` of attack until past the stall, the coefficients
  `lift`, `induced_drag`, `profile_drag`, `body_drag`, `drag` and `moment`
  (about the center of gravity, nose up), and `lift_to_drag`;
- `derivatives` (per radian) and `controls` (each one's `lift`, `side`,
  `roll`, `pitch` and `yaw` for a degree; roll to the right and yaw with the
  nose to the right are positive);
- `flight` and `at_stall`: their `speed`, `angle` and `strips`, each with its
  `surface`, `at` (in the design), `width`, `chord`, `lift_per_span` (N/m),
  `lift`, `drag`, `moment`, `angle`, `reynolds`, `stall_margin` (the part of
  its highest lift it has left) and `trusted`;
- `notes`, `warnings` (what makes these numbers less sure, or an aircraft
  that is not stable or cannot be balanced) and `limits`, what the method
  leaves out, in words.

`simulation_field` colors the wing, the tail and the fin by `stall_margin`
(the default), `section_lift` or `lift_per_span`, with `load_case` `flight`
(the default) or `stall`; the bodies without a value are apart in `plain`
(`points`, `triangles`). A surface with `mirror` has both halves here, the
one that is not modelled as the other's mirror image. Its `along` gives three numbers for each point: the
places in the results' `strips` of the two strips it lies between and the
share of the way from the first to the second, so that the strips of
`simulation_air_forces` color the same points in another flight. `simulation_studies` gives a solved study's
`aerodynamics_results` (`stall_speed`, `lift_to_drag`, `stability_margin`,
`current`). The results folder keeps them in `<key>.aero.json`, counted and
cleared with the other results; the key follows the shapes, their places,
their densities and the study's values, not its name.

**Method.** A vortex lattice over all surfaces, solved once; each strip is
then corrected until it carries the lift its own section has at its angle
and its Reynolds number, so that the drag of the sections, the stall, the
balance and the stability come out of one calculation. The fuselage adds its
friction, the suction behind its end where that is cut off, and what it takes
from the stability. Each section's lift, drag and
moment over every angle come from its own outline or the table given. On a
swept wing the outline, cut along the flight, is taken as the air across the
sweep meets it: thicker and more bent by 1/cos of the sweep, at most as for
45 degrees. The coefficients come by a trained model for a wing and by an
estimate for a tailplane and a fin, whose thin symmetric sections it gives
better, unless a surface's `section_source` says otherwise. What the chosen
source cannot tell is refused in words, and `notes` say when the trained model does not know an
outline. The trained model is NeuralFoil (P. Sharpe, MIT licence): its released
numbers, evaluated by MitCad's own code. The sources and what the method is held
against are in `core/aero/README.md` and `core/airfoil/README.md`.

Limits, also in `limits`: an estimate for fixed-wing models in air up to the
first stall, below 0.3 times the speed of sound, with rigid wings; whole
aircraft were not compared with measurements. Against measured airfoils at
model sizes the sections' drag was about 10 % off and their highest lift about
0.1 too high, so the real stall speed can be higher than told, by about 5 %
with sections of 4 to 6 % camber and 10 to 15 % with little or none: the unsafe
side. Against large measured wings the highest lift came out 7 to 23 %
too high, the most with sections over 18 % thick (`notes` say so), and the
lift-to-drag ratio 5 to 15 % too high. The lift of thin symmetric sections at
small angles, as in a tail, is less sure, and the neutral point with it: on a
glider of 1.6 m it lies at 80 mm with every section by the trained model, at
112 mm by the estimate and at 99 mm with the usual sources (`neutral_spread`).
The estimate
puts the drag about 30 % too high and the highest lift about 0.14 too low.
Below a Reynolds number of 60,000 (the estimate: 100,000) the drag and the
stall are uncertain, below 20,000 there is no result. A wing swept by more than
15 degrees without a tailplane balances at less lift in reality than told, up to
about 30 % faster; `warnings` say so. The control surfaces count as sealed
at the hinge: with an open gap of 1 % of the chord about 76 % of their effect
is left (Sears, NACA, 1941). The fuselage counts as smooth, and as
laminar below a Reynolds number of 500,000 unless `rough_surface` is on: wing
joints, hatches and a rough skin can make its friction up to 2.5 times as
large. Left out: the propeller's stream, the ground, the flow where wing
and fuselage meet, flutter.

## Simulation: test flight

The aircraft of an aerodynamics study flies as a rigid body with six
degrees of freedom: at 480 steps a second the air forces are summed over
the strips of its wings and tail, each with its own speed, angle and section
data, so that damping, stall and a bad balance follow from the design. The
aircraft is the study's ("Simulation: aerodynamics of an aircraft"):
its model is worked out from the bodies as they are, so a flight needs no
solve before it. A flight changes nothing: not the design, not the study's
results, not the undo history. A study of any other kind is refused
(`Bracket cannot fly: only an aircraft study gives the air forces of a
flight`).

A study keeps how its flight starts in `flight`, given to
`add_simulation_study` and `edit_simulation_study` (the whole object
replaces the study's; changing it keeps the results current; a study of
another kind refuses it: `Bracket: only an aircraft study takes flight
settings`):

| Field | Meaning | When left out |
|---|---|---|
| `height` | the center of gravity's start height over the ground, m (above 0, at most 1000) | 30 |
| `speed` | the start speed through the air, m/s (at most 100) | the speed at which the aircraft balances hands off |
| `wind_speed` | the steady wind 2 m over the ground, m/s; it grows with the height by the one-seventh power | 0 |
| `wind_direction` | where the wind blows from, degrees clockwise from the start heading: 0 a head wind, 90 from the right | 0 |
| `throttle` | the throttle at the start, 0 to 1: the share of the propeller study's rotation speed | 0 |
| `propeller` | the propeller study whose propeller pulls the aircraft; it must be solved | a glider: the throttle does nothing |

| Query | Fields | Result |
|---|---|---|
| `simulation_flight` | `study`, `seconds` (at most 600), `controls` (rows `{t, elevator, ailerons, rudder, throttle}` with growing `t`, straight between two rows; none: hands off), `every` (seconds between the states given, 0.1; at most 20,000 states), `start` (a `flight` object in place of the study's) | `trim` (null when the aircraft cannot be balanced, then `no_trim` says why), `states`, `events` (`stall`, `stall_end`, `ground` with its `speed`; each with its `time`), `end` (`reason`: `time`, `ground` or `broken`; `text`), `notes` |
| `simulation_flight_modes` | `study`, `start` | `trim`, `modes`, `stable`, `notes` |

- **Controls:** `elevator`, `ailerons` and `rudder` from -1 to 1: positive
  raises the nose, rolls to the right and turns the nose to the right. They
  are added to the trimmed elevator, so 0 goes on with the trimmed flight.
  `throttle` is the share of the propeller study's rotation speed; left out,
  the start's.
- **The propeller** pulls where its study's axis is in the design: its thrust
  and torque follow from the study's curves by the advance ratio, the airframe
  takes the torque's reaction, and its bodies' inertia makes it a gyroscope.
  Flown faster than it pulls it brakes, and with the throttle at 0 it stands
  still and brakes; one that turns freely or folds
  brakes less, which is left out (`notes` say so).
  It is refused when it pulls backwards. Its mass counts when its bodies are
  the aerodynamics study's too, or as an added mass.
- **A state:** `time` (s), `forward` and `right` (m, from the start along and
  across its heading), `height` (m), `roll`, `pitch`, `heading` (degrees),
  `speed` through the air and `climb_rate` (m/s), `angle_of_attack` and
  `sideslip` (degrees), `load_factor` (the lift in weights), `stalled` (the
  share of the wing and tail area past stall) and the `controls` as they are,
  the trim in them.
- **`trim`**, the steady straight flight: `speed` (m/s), `angle_of_attack` and
  `climb_angle` (degrees, negative in a glide), `elevator`, `throttle`,
  `neutral_point_behind` (mm behind the center of gravity; negative is
  unstable), `stalled`. It balances the lift, the thrust and the pitching: a
  running propeller's torque is not balanced and rolls the aircraft (`notes`
  say to which side).
- **`modes`**, the aircraft's own motions about it: `kind` (`fast_pitching`,
  `slow_pitching`, `side_swing`, `roll`, `spiral`), `text` (`The slow
  pitching motion: 4.6 s, halves in 7.1 s`; times under a second with two or
  three decimals), `period`, `time_to_half` and
  `time_to_double` (s; null when it has none) and `root` (its real and
  imaginary part, 1/s). `stable` is false when any but the spiral grows.
- **A motion's `shape`**, for a moving picture of it: the aircraft's way beside
  the steady flight, `forward`, `right` and `up` (m, along its own axes), and
  its turning, `roll` (to the right), `pitch` (nose up) and `yaw` (nose to the
  right) in degrees, each with an `amplitude` and a `phase` (degrees). At the
  time `t` each is `amplitude · e^(root[0] t) · cos(root[1] t + phase)`. The
  largest turning is 1° at phase 0 and the others are in proportion; the motion
  is a small one, so all six may be made larger or smaller together.
- An aircraft that cannot be balanced is refused in words (`hands off, the
  nose rises at every speed: move the center of gravity forward, or give a
  speed to start from`). With a `speed` it flies all the same. The center of
  gravity is named only when moving it gives a stable balance; else the answer
  is `no steady flight was found: give a speed to start from`.

```json
{"query": "simulation_flight", "study": "Aircraft1", "seconds": 20, "every": 0.5,
 "controls": [{"t": 0}, {"t": 2, "elevator": 0.3}, {"t": 3}],
 "start": {"height": 50, "wind_speed": 3}}
```

Limits, also in `notes`: rigid fixed-wing models at low speed; stall is
quasi-steady, so stall and spin are indicative only and spins are not
validated; the downwash is good to about 15 to 20 degrees of angle of attack;
the air that moves with the wing is left out (told when it is above 10 % of
the aircraft's mass); the air is the study's at every height (at 1000 m its
speeds are about 5 % too low, by the standard atmosphere of ISO 2533); no ground effect, take-off, landing roll, propeller
wash, gusts or thermals. The method and what it is held against are in
`core/flight/README.md`.

## Simulation: air forces in any flight

`simulation_air_forces` gives the aircraft of a solved aerodynamics study
("Simulation: aerodynamics of an aircraft") at any speed, angle of
attack, sideslip and deflection of its control surfaces, for numbers and a
picture that follow a slider. It needs no new solve: the study's matrix is kept
in the session, and only the strips are brought to their sections' lift again, a
million multiplications near the solved flight and at most about six million
farther off. Results that came from the results folder work their matrix out
once, with the first query.

```json
{"query": "simulation_air_forces", "study": "Aircraft1", "speed": 10, "angle": 4,
 "sideslip": 0, "controls": {"Elevator": -3}}
→ {"study": "Aircraft1", "speed": 10, "angle": 4, "sideslip": 0,
   "controls": {"Elevator": -3, "Ailerons": 0, "Rudder": 0},
   "coefficients": {"lift": 0.78, "drag": 0.047, "induced_drag": 0.023, "profile_drag": 0.024,
                    "body_drag": 0, "side": 0, "roll": 0, "pitch": 0.02, "yaw": 0},
   "forces": {"lift": 14.2, "drag": 0.86, "side": 0, "roll": 0, "pitch": 0.07, "yaw": 0},
   "lift_to_drag": 16.6, "load_factor": 2.4, "stall_margin": 0.29,
   "strips": [{"surface": "Wing", "at": [57, 0, -795], "stall_margin": 0.6, …}, …],
   "solved": {"speed": 8, "angle": 0.5, "sideslip": 0, "controls": {"Elevator": 0.7, …}},
   "range": {"angle": [-9, 13], "sideslip": [-15, 15], "speed": [1.6, 102], "deflection": [-25, 25]},
   "warnings": []}
```

- `speed` (m/s), `angle` and `sideslip` (degrees, the air from the right
  positive) and `controls`, each surface's deflection by its name (degrees: the
  trailing edge down, ailerons that roll to the right and a rudder that turns
  the nose to the right are positive). What is left out is as in the solved
  flight, `solved`; with nothing given the answer is the stored result.
- `coefficients` are by the wing's area, `roll` and `yaw` also by its span and
  `pitch` by its mean chord; `forces` are in N, their moments about the center
  of gravity in N·m. `side` points to the right, `roll` is to the right,
  `pitch` nose up, `yaw` nose to the right.
- `load_factor` is the lift in weights (null without a mass). `strips` are as
  in `simulation_results`; `stall_margin` is the least of theirs, below 0 when
  a part is past its stall, which `warnings` says too.
- `range` is where the method holds for this aircraft, for a slider's ends:
  `angle` from a little lift downward to just past the highest lift, `speed`
  from a Reynolds number of 20,000 to 0.3 times the speed of sound. Beyond it
  the query is refused in words, as before the solve (`Aircraft1: solve it
  first`) and after a change (`Aircraft1: it changed since it was solved:
  solve it again first`).

## Simulation: parameters and kept results

A flow study (propeller, wind turbine, pump, external flow or aerodynamics) lists the design's
parameters its user chose, changes them, keeps its results under names to
compare, and solves a range of one or two of them. The same commands serve
each of these kinds and a static study, whose numbers and whose range over an
Aircraft Load's flight are in "Simulation: aircraft loads"; a study of any other
kind is refused.

<!-- unfinished: loudspeaker -->
A loudspeaker study lists parameters, keeps results and solves a range the
same way.

<!-- /unfinished -->

| Command | Fields | Result |
|---|---|---|
| `set_simulation_parameters` | `name`, `parameters` (names, at most 20, in place of those listed) | `parameters` |
| `change_simulation_parameters` | `name`, `values` (`{"Pitch": "160 mm"}`: a number in mm, radians or without a unit, or a text with units) | `changed` |
| `keep_simulation_result` | `name`, `result` (its name; the next free `Result 1` when left out) | `result` |
| `rename_simulation_result` | `name`, `result`, `new_name` | `result` |
| `delete_simulation_result` | `name`, `result` | |
| `use_simulation_values` | `name`, and either `result` or `step` (of the last range, from 1) | `changed` |
| `solve_simulation_range` | `name`, `parameters` (one or two of `{parameter, first, last, steps}`), `cache`, `gpu` (true) | as `simulation_range` |

| Query | Fields | Result |
|---|---|---|
| `simulation_parameters` | `study` | `parameters`: `name`, `value`, `text`, `min`, `max`, `problem` |
| `simulation_comparison` | `study` | `present`, `rows` and the columns below |
| `simulation_range_estimate` | `study`, `parameters`, `gpu` | `steps`, `seconds`, `note` |
| `simulation_range` | `study`, `best_by`, `goal` (`highest`, `lowest`) | `solved`, `current`, `ended`, `steps`, `range`, `rows`, `best` and the columns below |

- **A parameter's change** is the ordinary parameter edit: the design itself
  changes, all values in one undo step, and the study's results are out of
  date. `changed` names every parameter whose value changed, those that follow
  among them. Refused in words: an unknown parameter, a text, a measured one,
  and one an expression drives (`Twist is driven by the expression
  “Pitch / 2”: change Pitch instead`). A listed parameter the design has lost
  stays listed, with its `problem`; a rename is followed.
- **Keep Result** stores what is compared, not a mesh or a flow field: the
  numbers, the curves, the warnings, the values of the study's parameters and
  its settings. It is saved with the design (at most 50 for each study), and a
  design without any is written as before. Refused without a result in this
  session, while the study is being solved, and when the result is out of
  date. Each of keeping, renaming and deleting is one undo step. A copy of a
  study lists its parameters and keeps nothing; another type of study drops
  the kept results.
- **Use These Values** puts the parameters' values of a kept result, or of a
  step of the range, back into the design in one undo step. It is refused
  whole where the design has one of them no more, an expression drives it now,
  or its limits do not take the value.
- **A range** is solved on a copy of the design: the design, its undo history
  and the study's present result stay as they are. Each parameter takes 2 to
  50 evenly spaced values, at most 200 steps in all, the first parameter the
  slower one. The steps are solved one at a time, for an airflow too. A step
  whose design fails, or that cannot be solved, is a row with its `failure`.
  A cancelled range keeps its finished steps (`ended`: `running`, `done`,
  `cancelled`). The session keeps the last range of each study; it is not
  saved. With `cache` each step's results are read from the folder when it has
  them, and written to it. A step with the design an airflow study is already
  solved for in this session takes that result and is not solved again.
- **The estimate** comes before the start: `steps`, and `seconds` for all of
  them, from the study's last solve in this session (an airflow's from its
  cells). `seconds` is null, with a `note`, before there is anything to go by.
- **The columns** of a comparison and of a range have one value for each row,
  null where a row has none: `parameters` (`name`, `values` in mm, radians or
  plain, `texts`, `differs`), `settings` (`name`, `unit`, `values`,
  `differs`), `settings_differ`, `numbers` (`name`, `unit`, `values`) and
  `curves` (`name`, `unit`, `over`, `over_unit`, `lines` of `{x, y}`).
- **The rows** of a comparison are the kept results in the order they were
  kept (`name`, `kept`, `warnings`) and, while it is current, the present
  result last, without a name. `present` is `none`, `running`, `out_of_date`
  or `current`. A range's rows have `step`, `values`, `texts`, `failure`,
  `warnings` and `seconds`.
- **`best_by`** names a number (`efficiency`); `best` is then the `step` with
  its highest or lowest `value`. An unknown name is refused with the names
  there are.

The numbers by kind, in this order:

| Kind | Numbers | Curves |
|---|---|---|
| propeller | `thrust` (N), `torque` (N·m), `power` (W), `efficiency`, `figure_of_merit`, `ct`, `cp`, `advance_ratio`, `tip_mach`, `reynolds`, `stalled`, `end_speed` (m/s), `diameter` (mm) | over `flight_speed` (m/s) |
| wind turbine | `power` (W), `torque` (N·m), `thrust` (N), `power_coefficient`, `thrust_coefficient`, `tip_speed_ratio`, `starting_torque` (N·m), `best_rotation_speed` (rpm), `best_power` (W), `best_power_coefficient`, `runaway_speed` (rpm), `stalled`, `tip_mach`, `reynolds`, `diameter` (mm) | `power_coefficient` and `thrust_coefficient` over `tip_speed_ratio`; `power`, `power_at_best_speed` (W) and `best_rotation_speed` (rpm) over `wind_speed` (m/s) |
| pump | `flow` (m³/h), `flow_low`, `flow_high`, `head` (m), `pressure_rise` (bar), `shaft_power` (W), `efficiency` (%), `torque` (N·m), `npsh_low`, `npsh_high` (m), `specific_speed`, `throat_area` (mm²), `outlet_diameter` (mm) | over `flow` (m³/h) |
| airflow | `drag`, `lift`, `side`, `largest_across` (N), `drag_coefficient`, `lift_coefficient`, `side_coefficient`, `frontal_area` (mm²), `shedding_frequency` (Hz), `reynolds`, `cell_size` (mm) | the forces over `time` (s) |
| aerodynamics | `stall_speed` (m/s), `stall_angle` (°), `highest_lift`, `best_lift_to_drag`, `best_glide_speed`, `speed` (m/s), `lift_to_drag`, `drag` (N), `sink_rate` (m/s), `angle_of_attack`, `elevator` (°), `stability_margin`, `ahead_of_neutral_point` (mm), `neutral_point_spread` (mm, only when `neutral_spread` is there), `mass` (kg), `area` (mm²), `span` (mm) | over `angle_of_attack` (°) and over `speed` (m/s) |

A number a result does not have is left out: a propeller standing still has no
efficiency.

```json
{"cmd": "set_simulation_parameters", "name": "Propeller1", "parameters": ["Pitch"]}
{"cmd": "solve_simulation_range", "name": "Propeller1",
 "parameters": [{"parameter": "Pitch", "first": "120 mm", "last": "180 mm", "steps": 5}]}
{"query": "simulation_range", "study": "Propeller1", "best_by": "efficiency"}
{"cmd": "use_simulation_values", "name": "Propeller1", "step": 4}
```

`mitcad-cli simulate <design> <study> --range "Pitch=120 mm:180 mm:5"` solves a
range of a saved design whose study lists the parameter.

## Simulation: load cases, forces and reactions

| Command | Fields | Result |
|---|---|---|
| `mesh_simulation_study` | `name` | `study`, `nodes`, `elements`, `bodies` (each body's checks), `idealised`, `from_cache` |

| Query | Fields | Result |
|---|---|---|
| `simulation_mesh_estimate` | `study`, `mesh` (mesh settings in place of the study's) | `study`, `elements`, `at_least`, `nodes`, `bodies` (`name`, `elements`, `at_least`, `refused`), `idealised`, `memory` (`needed`, `limit`, bytes), `fits` |

- **Load cases follow the loads.** An `edit_simulation_study` that gives
  `loads` and not `load_cases` keeps the cases in step in the same undo step: a
  load that has another name is renamed in them, and one that is gone leaves
  them. A renamed load is the new one that applies the same in the same places,
  else, when no load came or went, the new one of the same type in its place in
  the list. An edit that gives `load_cases` is taken as it is and refused when a
  case names a load the study does not have. A case that has another name in its
  place in the list is still the one `eigen` or `nonlinear` solves, and the one
  a fatigue study's load cycles name.
- **A load in no case** is a `note` of `simulation_check`, and so is a case
  without loads: neither keeps the study from being solved.
- **A force by geometry:** a `force`, `remote` or `bearing` load takes
  `direction`; the length of its `force` is then its size, and the direction
  says where it points.
  - `{"type": "normal"}`, a `force` on flat faces only: straight into its own
    faces (with an `area` and no faces, those the area lies on), as a pressure
    pushes; `"flip": true` pulls. Faces that point in
    different directions are refused, and so is a curved face, which a
    `pressure` suits.
  - `{"type": "along", "reference": ...}`: along a straight edge, an axis, a
    sketch line, a round face's axis, or the normal of a flat face or a plane,
    in a feature's form (`{"body": "F1.b0", "face": "F1:top"}`, `"z"`, `"F5"`);
    `occurrence` where the reference is, when its component is placed more than
    once; `flip`.

  The direction is worked out on the design as it is, so it turns with the
  design and the results are then out of date. Geometry that is gone is a
  problem of `simulation_check`; adding or changing the load itself is refused
  then. A load with `direction` takes no `frame`, except a `remote` load, whose
  point and moment are given in it. A load without `direction` is written and
  read as before.
- **Reactions beside the loads:** each case of `simulation_results` (and of the
  solve's answer) has `reactions_sum` and `applied`, the supports' sum and the
  loads' sum, each a `force` (N) and its `moment` about the origin (N·mm). The
  two are equal and opposite. `applied` is what the mesh carries of the loads,
  a rotation's and a gravity's share among them; contact and bolt forces are
  inside the assembly and are left out. A nonlinear study's is the load at the
  step. A mode's shape has neither.
- **Generate Mesh:** `mesh_simulation_study` meshes the study's bodies without
  solving. It needs no support and no load. The mesh is the session's, and
  `solve_simulation_study` uses it body by body as long as the body's shape, its
  place and the study's mesh sizes on it stay as they are; a load, a support or
  a material changes no mesh, except a load's `area`, which the mesh is finer
  on. A study without a mesh (a propeller's, a pump's,
  an airflow's, an aircraft's) is refused. Beams and shells are divided by the
  solve and are listed in `idealised`.
- **`simulation_mesh`** answers that mesh, with `meshed` true, `solved` false and
  no `solver`, when the study has no current results; else its results' mesh,
  `meshed` and `solved` true. With `"brief": true` it answers what the mesh is
  without its surface, edges and worst elements.
- **The estimate** counts the elements the mesh sizes give on each body's
  surface and inside it, without meshing. `elements` is about how many the mesh
  will have, not a lower bound: the finished mesh may have fewer or more. Where
  the largest size alone makes the mesh it is mostly within a few percent. The
  mesher halves a body's edges until they are short enough, so its surface can
  have more triangles than the size asks for; each brings about two elements
  more, and they are counted. A wall thinner than its elements has a
  number that follows its area, not its volume, and is counted so: 1.5 elements
  for each triangle of its surface where the mesher keeps its first division, as
  in a plain plate, and about two where it divides them further. Along a face
  narrower than its elements, such as a ledge, the mesher makes smaller ones,
  about twice as large as the face is wide, and they are counted too. The number is within about 25 %
  for a plate or a frame of such walls. It is less sure where a wall is between
  one and two elements thick, and for a body with many small curved faces or
  short edges, whose finished mesh can have up to about twice as many elements.
  `at_least`: counting stopped
  there, as the sizes ask for more elements than a mesh can have; `elements`
  is then about the fewest they ask for.
  `refused`: why a body's sizes could not be read. `memory.needed` is about what
  the study's analysis takes for so many elements, null for a topology study,
  which solves on a grid of its own; `fits` is false when that is more than
  `memory.limit`, half of the computer's free memory and at least 1 GiB. The
  solve decides by its own mesh.

```json
{"cmd": "edit_simulation_study", "name": "Bracket",
 "loads": [{"name": "Push", "faces": ["F1:side2"], "type": "force", "force": [250, 0, 0],
            "direction": {"type": "normal"}}],
 "load_cases": [{"name": "Working", "loads": [["Push", 1]]},
                {"name": "Limit", "loads": [["Push", 1.5]]}]}
{"query": "simulation_mesh_estimate", "study": "Bracket", "mesh": {"max_size": 2}}
{"cmd": "mesh_simulation_study", "name": "Bracket"}
```

## Simulation: supports, point masses and liquids

Four conditions a part has round it (the data in
`core/model/src/simulation/conditions.rs`, found in the design by
`core/model/src/document/simulation_conditions.rs`), given in the `supports`
and `loads` of `add_simulation_study` and `edit_simulation_study`.

```json
{"cmd": "add_simulation_study", "name": "Rack", "bodies": ["F1.b0"],
 "supports": [{"name": "Feet", "faces": ["F1:bottom"], "type": "elastic",
               "stiffness": 2000, "along": "all"}],
 "loads": [{"name": "Motor", "faces": ["F1:top"], "type": "point_mass",
            "point": [50, 10, 40], "mass": 1.5, "inertia": [900, 900, 400]},
           {"name": "Weight", "type": "gravity"},
           {"name": "Water", "faces": ["F1:side0"], "type": "pressure", "pressure": 0,
            "liquid": {"density": 1, "surface": {"body": "F1.b0", "face": "F1:top"}}},
           {"name": "Foot", "type": "force", "force": [0, 0, -90],
            "area": {"sketch": "F3", "regions": ["r{c1}"]}}]}
```

- **`elastic`** (a support; faces only): `stiffness`, over all its faces
  together in N/mm, or with `per_area` true per area in N/mm³; `along`
  `normal` (default: along the faces' normal only) or `all` (alike in every
  direction). It pushes and pulls. It holds a body in the check for free
  motions in the directions it has stiffness, and its reaction is listed
  with the other supports'. Static, thermal stress, modal, buckling and
  nonlinear studies.
- **`point_mass`** (a load; faces only): `mass` (kg) at `point` (mm, in the
  design or in its `frame`, a coordinate system), carried onto the faces as
  a `remote` load is; `inertia` (kg·mm² about the three axes through the
  point, left out: none). Every `gravity` and `rotation` load pulls it, and
  it counts in a modal study's mass. It adds no stiffness. It belongs to
  every load case: a load case that lists it is refused. As a study's only
  load it is a problem of the check; with other loads but no gravity and no
  rotation, a note.
- **`liquid`** of a `pressure`: `density` (g/cm³, default 1) and either
  `surface` (a planar face or a plane, with `occurrence` when its component
  is placed more than once) or `height` (mm above the design's origin,
  against gravity). The liquid's pressure is ρ g times the depth below the
  surface, nothing above it; `pressure` (MPa) is that of the gas on it in a
  closed tank and acts on the whole faces, above the surface too. Gravity is the study's first `gravity` load's, standard gravity
  along -Z without one. A surface that is not square to gravity is refused. Other gravity loads and
  the load cases' factors for gravity do not change the liquid, which is a
  note.
- **`area`** of a `force` or a `pressure`: `sketch` (its uid), `regions`
  (its profiles' region keys) and `occurrence` when the sketch's component
  is placed more than once. The load acts inside the profiles only,
  integrated over the part of each surface triangle inside them, so the
  force keeps its size and its moment on any mesh. `faces` may be left out:
  the faces the area lies on, within `contact_tolerance`, are found. The
  mesh is finer on the area unless the study gives those faces a local size.
  The area follows its sketch, and a changed sketch makes the results out of
  date. An area that lies on none of the faces is refused. In place of
  `sketch` and `regions` an area may have an `outline`, which a load keeps
  when its sketch goes with its component's features ([below](#simulation-studies-in-copies-and-moves)):
  `origin`, `x_axis` and `y_axis` of its plane and `loops`, the closed
  boundaries (holes among them), each its curves in order as a sketch
  profile's segments (`{"type": "circle", "center": [40, 30], "radius": 8}`),
  in the coordinates of the component `occurrence` places, or the design's.
  It follows that occurrence and no sketch.
- **Refusals** of an area or a liquid come when a load is given or changed.
  When the design leaves one later (its sketch moved off the face, its
  surface tilted), `simulation_check` lists it as a problem, and the study
  can still be edited.
- **Beams and shells** take point masses. An elastic support, a liquid or an
  area on one is refused in words. **Topology studies and infill
  optimization** take liquids and areas, and refuse elastic supports and
  point masses.
- **`simulation_glyphs`**: a glyph the view hatches has `hatched` true (a
  pressure's faces, a load's area: its `triangles` are the area's own). A
  point mass has its center in `points`, lines to the faces that carry it in
  `segments`, and an arrow for its weight when the study has gravity.
- **The report** names each one's values in its unit system.

Tests: `core/fea/tests/solver/conditions.rs`,
`core/fea/tests/structure/conditions.rs`,
`core/model/src/simulation/conditions_tests.rs`,
`tools/cli/tests/simulation_conditions.json` (each against its hand
calculation).

## Thermal studies over time

How bodies warm up and cool down (the data in
`core/model/src/simulation/transient.rs`, the solver in `mitcad-fea`'s
`transient.rs`). A study of the kind `thermal` with `over_time` is solved from
a starting temperature to an end time; without it, or with `false`, it is
steady as [above](#thermal-simulation-studies). Times are in seconds,
temperatures in °C.

```json
{"cmd": "add_simulation_study", "name": "Cooling", "kind": "thermal", "bodies": ["Body1"],
 "thermal": [
   {"name": "Air", "bodies": ["F1.b0"], "type": "convection", "coefficient": 25, "ambient": 20},
   {"name": "Coil", "type": "heat_generation", "power": 50000,
    "time_table": [[0, 1], [600, 1], [600, 0]]}],
 "over_time": {"end": 3600, "start": 20}}
{"cmd": "edit_simulation_study", "name": "Cooling", "over_time": false}
{"query": "simulation_results", "study": "Cooling", "time": 600}
{"query": "simulation_field", "study": "Cooling", "quantity": "time_to_reach", "reach": 60}
```

- **`over_time`** (`add_simulation_study`, `edit_simulation_study`; the whole
  object replaces the study's): `end`, the end time; `step`, a fixed time step
  (left out: chosen by an error estimate, 0.1 % of the range of temperatures);
  `start`, the temperature every body starts from (default 20), or
  `start_study`, a steady thermal study whose conditions are solved on this
  study's mesh for it. A change to another kind drops it.
- **`time_table`** of a thermal condition: rows of a time (never falling) and a
  factor (0 or more), linear between them, the first and the last held before
  and after; two rows of one time are a jump. The factor multiplies a flux, a
  power, a convection's coefficient and an emissivity (at most 1 with it). A
  fixed temperature goes from the place's starting temperature (0) to the
  condition's (1), and the place is let go for as long as the factor stays 0.
  Without a table a condition is constant. A steady study does not read the
  tables.
- **`temperatures.time`** of a thermal stress study: the time whose
  temperatures it takes when its thermal study goes over time; the end time
  when left out.
- **Check:** each body's material needs its density and its specific heat
  (`body Body1: specific heat not given for Steel`), the starting study must
  be there and steady, and a chosen time within the thermal study's. A study
  over time needs no condition that sets a temperature level.
- **Results** (`simulation_results`, the solve's answer): `thermal` is of the
  last time solved, or of the query's `time` (between the solved ones, linear
  between the kept times), with `time` and `over_time`: `end`, `completed`
  (false when it was cancelled on the way), `automatic`, `steps`,
  `first_order_steps`, `step_range`, `factorisations`, the kept `times`, the
  `highest` and the `lowest` temperature of the whole time (`value`, `time`,
  `at`), `stored` (J, what the bodies hold more than at the start), `brought`
  (J by condition, their sum is `stored`) and `probes` (the study's, each with
  its `temperatures` at the kept times, null outside the bodies) and
  `warnings` (typed steps too long, in words). A probe
  (`at`) adds `over_time`, rows of `time` and `temperature`.
- **Field** (`simulation_field`): `time` for a temperature or a heat flux (the
  last one when left out), given back as `time` with the study's `end`. The quantity `time_to_reach`
  with `reach` (°C) is the time (s) each place first has that temperature,
  from below or above; `not_reached` counts the nodes that never do, which
  are valued with the last time.
- **VTK file:** `solve_simulation_study` takes `time` for it, and
  `mitcad-cli simulate … --vtk <file> --time <seconds>`.
- **Cancel** keeps the steps solved: the results are shown as they are, and
  Solve solves again. At most 200 times are kept (fewer of a mesh of more than
  100 000 nodes, at least 10): every second one goes when there are more, and
  `steps` says how many were solved.
- **Key:** the results key also follows the end, the step and the start, the
  tables, the heat capacities and the starting study's own key.
- **Not part of it:** melting and boiling, and values that change with the
  temperature.

The scheme (Alexander's second-order, L-stable diagonally implicit method, a
lumped heat capacity, the repair that keeps every temperature in the range of
the conditions and the start) is described with its sources in
`core/fea/src/transient.rs`.

Tests: `core.fea` (`core/fea/tests/thermal/transient.rs`: a small body, a wall
and a thick body against their closed solutions, the order of the error, the
steady end, the heat balance, the range at steps too short and too long),
`core.model` (`core/model/src/simulation/transient_tests.rs`),
`cli.simulation_thermal_over_time` and `cli.simulate_over_time`.

## Simulation: fatigue

A study of `kind` `fatigue` tells how many times the loads of a static study
may repeat before its bodies crack, and where. It has no bodies, supports,
loads or mesh of its own: it names a static study, whose load cases repeat.
Solving it solves the static study first when that is not current; a change of
the static study, or of a material's S-N curve or strengths, makes its results
out of date.

```json
{"cmd": "add_simulation_study", "kind": "fatigue", "fatigue": {
  "study": "Static1",
  "events": [
    {"name": "Start", "cycles": 100000, "type": "zero_to_full", "load_case": "Service"},
    {"name": "Brake", "cycles": 5000, "type": "between", "load_case": "Service", "other": "Braking"}],
  "criterion": "signed_von_mises", "mean_stress": "goodman",
  "finish": "machined", "diameter": 20, "loading": "bending", "reliability": 99, "notch": 1}}
```

| Field of `fatigue` | What it holds |
|---|---|
| `study` | the static study, or a vibration study whose stress swings; renaming it is followed |
| `frequency` | of a vibration study only: the frequency its stress is taken at, Hz; left out, that of its largest stress ([vibration](#simulation-vibration)) |
| `events` | the load cycles, at most 50; the damage of all of them adds up (Miner's rule), counted as if they took turns |
| `criterion` | `signed_von_mises` (the default): the von Mises stress; as a mean stress it counts whole where the mean of the normal stresses pulls and in a pure twist, less with pressure beside the twist, and not at all where nothing pulls; `largest_principal`: the highest and the lowest principal stress, each with its own mean stress, of which the more harmful counts |
| `mean_stress` | `goodman` (the default), `gerber`, `soderberg` or `none`; a mean compression is never counted as a help |
| `finish` | `polished`, `ground`, `machined` (the default), `hot_rolled`, `as_forged` |
| `diameter` | the diameter of the loaded section, mm, at most 254; left out, the size is not counted, nor is it with `axial` |
| `loading` | `bending`, `axial` (the default: 0.85 of the limit, less than a bent section up to 34 mm keeps by its size; a thicker one is the weaker with `bending` and its `diameter`), `torsion`: with `largest_principal` the curve and the mean stress then count by the strengths in shear |
| `reliability` | the share of parts that stand the endurance limit: 50, 90, 95, 99 (the default), 99.9 or 99.99 %. It fades out towards 1000 cycles: of 99 % about 95 are left at 100 000 cycles, 80 at 10 000 and 50 at 1000. It counts from a mean curve: 50 for an `sn_curve` that already has a margin |
| `notch` | the fatigue notch factor of a notch that is not modelled, 1 (none) to 10; it divides the curve |

Each of `events` has `cycles`, a `name` if wanted, and a `type`:

| `type` | The cycle | Fields |
|---|---|---|
| `reversed` | the load case one way and the other | `load_case` |
| `zero_to_full` | from no load to the load case | `load_case` |
| `ratio` | from the load case to `ratio` times it | `load_case`, `ratio` (under 1) |
| `between` | from one load case to another | `load_case`, `other` |
| `history` | factors of the load case one after another | `load_case`, `factors`, `file` (a name, for people) |

`load_case` may be left out when the static study has one load case only. A
history is counted into cycles by the rainflow method; `cycles` is then the
number of its passes. Between two load cases the amplitude is half the
difference of the two stress tensors, so that a stress that turns its direction
is not lost.

Every load of the load case is multiplied, also one that stays on in use, as
weight or a prescribed movement: a steady load needs two load cases, with and
without the others, and `between`.

Several `events` count as if they took turns, the careful side: where the highest
stress of one and the lowest of another are further apart than either's own, they
make a cycle as often as both come, in the place of the two's own largest cycles
(ASME III NB-3222.4(e)(5)). A load from the left and one from the right, each
`zero_to_full`, are so a fully reversed stress.

Cycles under the endurance limit do no damage where every cycle of the place is
under it. Where one is over it they count by a line that goes on under the limit
with the exponent `2k - 1` in the place of the curve's `k` (Haibach's rule); the
`life` of such a cycle alone stays null.

In `edit_simulation_study` the whole object replaces the study's. Another kind
refuses it (`only a fatigue study takes load cycles`), and a fatigue study
refuses bodies, materials, supports, loads and load cases.

**The S-N curve** of a body is its material's own (`sn_curve` with
`endurance_limit`, [app-and-agents.md](app-and-agents.md#material-properties)).
A steel without one (a metal with the density and Young's modulus of steels)
gets one estimated from its tensile strength, `estimated` true, with a warning
in the results. Any other material without a curve is refused in words by
`simulation_check`, and so is a plastic. The `simulation_fatigue_curve` query
gives the curves before any solve; with `fatigue` it tries values without
keeping them:

```json
{"query": "simulation_fatigue_curve", "study": "Fatigue1"}
→ {"study": "Fatigue1", "source": "Static1", "load_cases": ["Service", "Braking"],
   "bodies": [{"name": "Arm", "curve": {"material": "Steel", "estimated": true,
     "specimen": [[1, 400], [1000, 360], [1000000, 200]],
     "part": [[1, 400], [1000, 360], [1000000, 121]],
     "specimen_limit": 200, "part_limit": 121,
     "factors": {"finish": 0.83, "size": 0.9, "loading": 1, "reliability": 0.81, "notch": 1}}}],
   "units": {"stress": "MPa", "life": "cycles"}}
```

Points are `[cycles, stress amplitude]`, straight between them in logarithms. A
body without a curve has `curve` null and `problem`; without a usable static
study `source` is null with a `problem`. The factors multiply the curve at the
endurance limit and fade out towards 1000 cycles; `notch` divides all of it.

The `simulation_load_history` query reads a CSV `path` (or `text`): `columns`,
and with `column` (or when there is only one) the turning points as `factors`
with the number of `values` read, `lowest` and `highest`. Lines that begin with
`#` are left out; a semicolon or a tab may separate the columns, and the numbers
may then have a decimal comma. It reads a file, so agents over MCP cannot call
it: they give the event's `factors` themselves.

`solve_simulation_study` and `simulation_results` give `analysis` `fatigue`
with:

- `verdict` in words (`Lasts the 10 000 cycles 3.2 times: a crack starts after
  about 32 000`, `Cracks after about 84 000 cycles, before the 100 000 asked
  for`), and of the body that cracks first (`worst_body`, an index): `life` in
  cycles, in the events' proportions, and `repeats`, how many times it lasts the
  `cycles` asked for (both null without end), `damage` (1: used up) and its
  place `at`;
- `safety_factor`, what the loads can be multiplied by for those cycles (at most
  100): the lowest over every body's surface, with its place `safety_factor_at`
  and its body `safety_factor_body` (an index). The place that cracks first and
  the one whose loads can grow the least are not always the same;
- `bodies`: the same for each with its `name`, `curve` as above,
  `largest_stress` (von Mises, MPa) with its place, `yield_strength`,
  `yield_safety_factor` (the yield strength over that stress: what the loads can
  grow to before the first of them makes the material yield; null without a
  yield strength; `warnings` says when it is the lower one) and `events`: each
  one's `damage` (with its part of the cycles it makes with another), and of
  its own most damaging cycle there the `amplitude` and `mean`, the fully
  reversed stress that does as much (`reversed`; null when the mean stress
  alone breaks the part) and the `life` of it alone; and `together`, the
  cycle two of them make when they take turns (`names`, `amplitude`, `mean`,
  `reversed`), null where it does no more harm than each one's own;
- `source`, `units`, `warnings` (an estimated curve, a stress over the yield
  strength, a life under a thousand cycles, a load that hardly matters, load
  cycles that do more harm in turn than alone) and
  `limits`, the method's own, in words.

With `at`, `probe` has `life`, `damage`, `fatigue_safety_factor` and
`equivalent_alternating_stress` at the surface nearest to the point.
`simulation_field` colors the bodies by the same four quantities (`life` when
left out), undeformed, with `scale_type` (`logarithmic` for the life), `or_more`
(the value that stands for everything over it: 1e9 cycles, a factor of 100, for
the equivalent alternating stress the tensile strength where the mean stress
alone breaks a place, else null) and `worst_at`, where the first crack starts. Only the surface is calculated: a
section and iso-surfaces are refused, as are a load case, a VTK file and
`simulation_mesh`. `simulation_studies` gives a solved study's
`fatigue_results` (`verdict`, `life`, `repeats`, `damage`, `safety_factor`,
`estimated`, `current`). `simulation_report` holds the settings, the load
cycles, the verdict, each body's curve with its factors, what each load cycle
does and the limits.

The results are kept in the session, not in the results folder: they follow from
the static study's stored results in a moment, and `simulation_results` works
them out again when it finds those (for a study added in this session from its
first solve on). A solve's progress gives the static study's
stages, then `fatigue`.

A static study with bolts or with contacts that open and slide is refused,
because its stresses do not follow the loads in proportion, and so is one with
beams or shells. The method, its sources with their equations and its limits are
in `core/fea/README.md`, "Fatigue". Code: `core/fea/src/fatigue/`,
`core/model/src/simulation/fatigue.rs` and `load_history.rs`,
`core/model/src/document/simulation_fatigue.rs`,
`core/model-api/src/simulation_fatigue.rs`. Tests:
`core/fea/src/fatigue/tests.rs`, `core/model/src/simulation/fatigue_tests.rs`,
`cli.simulation_fatigue`.

## Simulation: experimental

Simulation is experimental: its results can be wrong. Whoever reads a study's
numbers is told so where the numbers are, and an assistant that reads them
tells its user.

- **Answers with results** have `experimental` (`true`) and
  `experimental_notice`, the text for the user: "MitCad Simulate is
  experimental: its results can be wrong. Do not size a real part, wing or
  machine by them alone. Check them by hand or with another program." They are
  the answers of `solve_simulation_study` and `solve_simulation_range`, and of
  the queries `simulation_results`, `simulation_report`,
  `simulation_comparison`, `simulation_range`, `simulation_air_forces`,
  `simulation_flight` and `simulation_flight_modes`. An answer with `solved`
  false has no numbers and neither field.
- **The report** has the text at its head, under the title, also before the
  study is solved.
- **VTK files** (`.vtu`, and an airflow's `.vtm`, `.vti` and `.vtp`) have it
  as a comment after the first line.

Code: `core/model-api/src/simulation_experimental.rs`. Tests: its own, the
report's in `simulation_report.rs`, `airflow_study_tests`,
`simulation_range_tests`, `cli.simulate_report` and `cli.simulation_views`.

## Simulation: wood

A study calculates a material as equally stiff in every direction, and a
wood's Young's modulus and thermal expansion are those along its grain. A
study with a body whose material is of the class Wood says so in words:

- **Check:** a note among `simulation_check`'s `notes`: "wood (Shelf) is
  calculated as stiff in every direction as along its grain, but across the
  grain it is 6 to 20 times softer"; a thermal stress study has a second one
  on the expansion. A note does not keep the study from being solved.
- **The results:** `material_notes` (an array of texts, empty for none) in
  the answers of `solve_simulation_study` and `simulation_results`, in the
  Results panel and in the report before the numbers. A fatigue study has
  them, those of its static study, among its `warnings`.

A body calculated as a beam has none, because it bends along its grain, and
neither has a thermal study, which reads no stiffness. The ranges are of the
USDA Wood Handbook's Table 5-1. Code: `core/model/src/simulation/wood.rs`,
`simulation_material_notes` in `core/model/src/document/simulation.rs`.
Tests: `wood.rs`'s own, `simulation_wood_tests`.

## Simulation: strengths and warnings

What a study's stresses are measured against, and what its answers say of
themselves:

- **Each body by its own strength.** `min_safety_factor`,
  `min_tensile_factor` and the `safety_factor` quantity take the strength of
  the body the stress is in, whatever the order of the study's bodies, and
  count the beams and shells (`body` names the one). A nonlinear study's
  plastic body yields at the stress its law starts at: the study's own
  `yield_strength` or the curve's first point. A topology study's shape has
  the lowest strength of the study's bodies, null when one gives none.
- **A body without a yield strength** has no safety factor: `values` and a
  probe's `value` are null there, and the lowest factor does not cover it.
- **A print strength study** has its own factors only (`printed`,
  `print_safety`, `material_safety`, `layer_safety`): `min_safety_factor` and
  the tensile strength are null and `safety_factor` is refused, as the infill
  is weaker than the solid plastic.
- **`warnings`** of `simulation_results` and `solve_simulation_study` is a
  list of sentences, empty when there is nothing to say: the bodies the safety
  factor does not cover; a plastic body stretched past its material's
  `elongation` or past the end of its stress–strain curve, or by more than 2 %
  when it gives neither; a body hotter than
  its material's `max_service_temperature`, or hotter than 100 °C (the
  strengths are those at room temperature). The Results panel and the report
  show them. The report also says at which share of the load a nonlinear study
  stopped.
- **`hidden`** of `simulation_field`: `min` and `max` are those of what is
  drawn, the bodies' surface or a section's rest. `hidden` gives the lowest and
  the highest value of all nodes where they lie beyond them, each `{"value":
  70, "at": [x, y, z], "body": "Block"}`, else null. A safety factor has only
  its lowest, a stress, a strain, a displacement and a heat flux only their
  highest, a temperature and a signed component both; an infill's density and
  `time_to_reach` neither. A contact quantity has no `hidden` (null).
- **A target mass** (`topology.mass`) needs bodies of one density: Check and
  the solve refuse others.

Code: `core/model-api/src/simulation_safety.rs`, `hidden_extremes` in
`core/model-api/src/simulation.rs`, `core/model/src/simulation/study_bodies.rs`.
Tests: their own, `cli.simulation_safety_factors`, `cli.simulation_inside`,
`cli.simulation_print_strength`.

## Simulation: axes that follow the design

A `pin` support and a `moment`, `bearing` or `rotation` load take
`axis_reference`, the geometry their axis is taken from:

```json
{"name": "Spin", "type": "rotation", "speed": 10000,
 "axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]},
 "axis_reference": {"reference": {"body": "F1.b0", "face": "F1:side0"}, "occurrence": "O1"}}
```

- **`reference`** is a round face (its axis), an axis, a straight or a
  circular edge, in a feature's form. **`occurrence`** is where it was picked
  when its component is placed more than once; without it the reference is
  where the study has its body.
- The axis is worked out on the design as it is when the study is keyed,
  solved, drawn and reported. A rotor that was moved still turns about
  itself, and its results are out of date. `axis` is still required: it
  keeps the numbers of the pick and does not count beside a reference.
- Geometry that is gone is a problem of `simulation_check` (`load Spin: its
  axis: ...`); adding or changing the axis itself is refused then. An item
  without an axis takes none.
- **An axis that is numbers only** stays where it was typed, as before. The
  `notes` of `simulation_check` say so of a rotation, and of a pin or a
  bearing load on cylindrical faces when its axis is that of none of them
  (more than 0.01 mm off).

Code: `core/model/src/simulation/axis_reference.rs`,
`core/model/src/document/simulation_axes.rs`. Tests: the first, `app.unit`
(`axis_reference`) and `cli.simulation_axes_follow`.

## Simulation studies in copies and moves

A study names bodies with the occurrences they are studied at, and faces,
edges and vertices without one. All of it follows the commands that change
those, so that the study goes on being about the same parts of the design:

- **Make Unique** (`make_unique`): a study of the occurrence studies the
  copy's bodies. Its materials, supports, loads, contacts, bolts, local mesh
  sizes, heated bodies, emissivities, fans and vents and the rest name the
  copy's bodies and faces, and a direction, the
  geometry of an axis or a coordinate system in the occurrence is the
  copy's. A study of several
  placements of a body keeps the original's names for those that stay and has
  the copy's beside them; a fan or a vent without an occurrence, and the
  face, edge or corner that hits first in a drop or that a ball hits, stay
  with the first placement that has it. A body or a coordinate system named without an
  occurrence stands at its component's first placement, and is the copy's
  when that was in the occurrence.
- **Moves** (`reparent_occurrence`, `move_to_component`): the occurrences
  lead to where the bodies, the geometry and the coordinate systems are now.
  `updated` of `reparent_occurrence` names the studies that followed.
- **Replace with a link** (`save_component_as_design` with `replace`) and
  **Discard History** (`discard_history`): the study names the component's
  new bodies and their faces. A direction, an axis or a liquid's surface taken from
  an origin, a sketch line or construction geometry that goes is fixed
  where it was, also when only the placement it was read at goes and its part
  is placed elsewhere too. A coordinate system that goes, or whose
  component's first placement does, is given up for the axes of
  the component's occurrence, or the design's when the component is the
  design itself, and the load's or support's numbers are turned into those,
  so that it acts as before. A load on an area whose sketch goes keeps the
  exact curves of its profiles as the area's `outline`, where they were,
  so it acts on the same part of the same body.

A change that a study cannot take (its new names would not make a study)
leaves the study as it was, and `simulation_check` says what is gone. The results are of the names the study had, so
after such a change the study is out of date and is solved again.

Code: `core/model/src/document/follow_studies.rs`,
`document/taken_in.rs`. Tests: `studies_follow_6512_tests` and
`taken_in_parts_6653_tests` (`core/model-tests/assembly`), and
`cli.simulation_area_taken_in` on the real kernel.

## Simulation: vibration

A study of `kind` `vibration`, **Vibration** in the app, tells how strongly its
bodies shake and how large their stress gets while loads swing, or while the
supports shake, over a range of frequencies (a harmonic response); or what a
random shaking of the supports does (a random vibration). The bodies,
materials (with a density), supports, bonded contacts, point masses and mesh are
the study's own, as a modal study's are.

```json
{"cmd": "add_simulation_study", "kind": "vibration", "bodies": ["Bracket"],
 "supports": [{"name": "Base", "faces": ["F1:side3"], "type": "fixed"}],
 "vibration": {
   "shaking": {"type": "supports", "direction": [0, 0, 1], "motion": "acceleration", "size": 5},
   "from": 10, "to": 500, "damping": 0.02, "mode_damping": [{"mode": 1, "damping": 0.01}]}}
```

| Field of `vibration` | What it holds |
|---|---|
| `shaking` | what shakes the bodies, by its `type` below; the loads by default |
| `from`, `to` | the range of frequencies, Hz; 10 and 1000 by default. A random shaking has its spectrum's |
| `damping` | the share of critical damping of every mode, 0.0001 to 0.5; 0.02 by default |
| `mode_damping` | modes with a share of their own, `{mode, damping}`; mode 1 is the lowest |

| `type` of `shaking` | What shakes | Fields |
|---|---|---|
| `loads` | every force, pressure, moment, remote and bearing load of the study, at the same frequency, between its size and its opposite | `phases`: `{load, phase}`, how many degrees that load is ahead |
| `supports` | all supports together, with the same amplitude at every frequency | `direction`, `size`, and `motion`: `acceleration` (g, the default), `displacement` (mm) or `speed` (mm/s) |
| `random` | all supports together, at random | `direction`, `spectrum`: 2 to 200 points `[Hz, g²/Hz]` with rising frequencies, straight between them on logarithmic scales |

Usual shares of critical damping: one piece of metal 0.002 to 0.01, bolted or
riveted metal 0.02 to 0.05, printed or molded plastic 0.01 to 0.04. At a natural
frequency the result follows it directly: half the damping doubles it.

In `edit_simulation_study` the whole object replaces the study's; a renamed load
keeps its phase. Another kind refuses it (`only a vibration study takes a
shaking`). `simulation_check` tells what is missing: supports, a load that
swings, and loads that do not swing (gravity, rotation, a liquid, a propeller's
load). Its `notes` name the loads that are not used while the supports shake.

`solve_simulation_study` and `simulation_results` give `analysis` `vibration`
and no `cases`; `vibration` holds:

- `verdict` in words (`The stress is the largest at 209 Hz, a natural frequency
  (mode 1): 34 % of the yield strength`), `safety_factor` (the yield strength
  over the largest stress; null without a yield strength), `shaking`, `from`,
  `to`, and `limits`, the method's own, in words;
- `modes`: every mode up to twice the highest frequency, each with its number
  `mode`, `name`, `frequency`, `damping`, `mass_fraction` (the share of the mass
  that a shaking along X, Y and Z moves) and `in_range`;
- `largest_stress` (von Mises, MPa), `largest_displacement` (mm) and
  `largest_acceleration` (g), each with its `value`, `at`, `body`, `frequency`
  and `mode` (null away from a natural frequency);
- `peaks`: where the largest stress of the bodies has a peak over the
  frequencies, with the `mode` and `name` of the mode that moves them the most
  there, `stress`, `displacement` and `acceleration`;
- `curve`: the lists `frequency`, `stress`, `displacement` and `acceleration`,
  the largest of the bodies at each frequency. The points gather around the
  natural frequencies by themselves;
- `bodies`: each one's `name`, largest `stress` with its place `at` and
  `frequency`, `yield_strength` and `safety_factor`;
- of a random shaking, in the place of the last four, `rms` and `three_sigma`
  (three times it, which is passed for 0.3 % of the time): `stress`,
  `displacement` and `acceleration`, each with its `value` and `at`. The bodies'
  `stress` and `safety_factor` are then of three times the RMS.

Every value is an amplitude: from the middle to the end of the swing. The
displacement is against the shaken supports; the acceleration is the place's
own, with the supports'. `warnings` tells when the stress passes the yield
strength, and when it still grows where the range ends (with the mode above it).

With `at`, `probe.vibration` has the point's `largest_stress` with its
`stress_frequency`, its `peaks` (`frequency`, `mode`, `name`, `displacement`,
`acceleration`) and its `curve`: `frequency`, `displacement`, `acceleration`,
`displacement_xyz` and `phase_xyz` (degrees ahead of a load without a phase, or
of the supports). Under a random shaking it has `rms` and `three_sigma` (`stress`,
`displacement`, `displacement_xyz`, `acceleration`, `acceleration_xyz`) and the
`curve` of the `displacement_density` (mm²/Hz) and `acceleration_density`
(g²/Hz), X, Y and Z together.

`simulation_field` takes `quantity`, `frequency` (Hz; that of the largest stress
when left out), `phase` (degrees; that of the largest movement when left out)
and `motion`:

| Shaking | `quantity` |
|---|---|
| `loads`, `supports` | over the whole range `largest_stress` (the default), `stress_frequency`, `largest_displacement`, `largest_acceleration`; at `frequency` `stress`, `displacement`, `acceleration` |
| `random` | `rms_stress`, `three_sigma_stress` (the default), `rms_displacement`, `three_sigma_displacement`, `rms_acceleration`, `three_sigma_acceleration`; the bodies are drawn undeformed |

`von_mises` stands for the default. The values are amplitudes and stay as the
phase goes on; the bodies are drawn as they are at the phase. With `motion` true
the answer has `motion`: `points`, the drawn points undeformed, and `re` and `im`,
so that the shape at a phase φ is `points + scale (re cos φ − im sin φ)` and can
be played without another query. The answer has `frequency`, `phase` and `mode`
beside the usual fields; sections (without `motion`), iso-surfaces, probes and
the outline are as in other studies. A load case and a VTK file are refused.

`simulation_studies` gives a solved study's `vibration_results` (`verdict`,
`safety_factor`, `random`, `current`). `simulation_report` holds what shakes the
bodies, the damping, the largest values, the peaks, the modes, the probes and
the limits. The results are kept in the results folder like a static study's.
Cancel Solve works in every stage.

**In a fatigue study.** `fatigue.study` may name a vibration study whose loads
or supports swing: its stress is then the one load case, `Vibration`, and the
load cycles must be `reversed`. `fatigue.frequency` chooses the frequency. Each
place counts with its own largest stress of the period. A random shaking is
refused.

What it leaves out: contacts that open and slide, yielding, supports that move
unlike each other, beams and shells, and the stress of steady loads. The method
and its sources are in `core/fea/README.md`, "Vibration". Code:
`core/fea/src/modal/vibration.rs`, `core/model/src/simulation/vibration.rs`,
`core/model-api/src/simulation_vibration.rs`. Tests:
`core/fea/tests/solver/vibration.rs` (closed forms) and
`core/fea/src/modal/vibration/tests.rs` (the direct solve),
`core/model/src/simulation/vibration_tests.rs`, `cli.simulation_vibration`.

## The progress of a nonlinear solve

A solve that runs the linear solver inside a loop of its own says where that
loop is, beside the `stage` and the `fraction` of the prepared solve's
progress (`progress`; the app's status line and session log read it). The
linear solver's runs inside the loop report no stages of their own.

- **A nonlinear study** has `nonlinear` from its first increment on: the load
  step being solved (`step` of `steps`), the load factor `reached` (0 to 1),
  the increment tried (`from`, `to`), the `iteration` within it (of
  `max_iterations`), how many times it is halved from a whole load step
  (`halvings` of `max_halvings`), how many `increments` have ended, and how
  many load steps can be looked at (`kept`) up to which load factor
  (`kept_load`, null before the first; "Simulation: the load steps kept
  so far"). The
  stage is `solve`, its `fraction` the load factor reached (`recovery` while a
  step's stresses are computed).

  ```json
  {"stage": "solve", "fraction": 0.015,
   "nonlinear": {"step": 2, "steps": 100, "reached": 0.015, "from": 0.015, "to": 0.01625,
                 "iteration": 7, "max_iterations": 50, "halvings": 3, "max_halvings": 10,
                 "increments": 12, "kept": 1, "kept_load": 0.01}}
  ```

  The prepared solve's `nonlinear_increments(from)` lists the increments that
  have ended, without the first `from`: `[{"step", "from", "to",
  "iterations", "residuals", "converged", "reason", "halved"}]`, `residuals`
  the relative residual of each iteration, the first before any correction, as
  in the results' `nonlinear.history` (null for one that grew without bound),
  `reason` in words when it did not converge, `halved` when it is tried again
  at half its size.
- **Contacts that open, close or slide, and preloaded bolts** (a static or a
  thermal stress study) have `contact` while their steps are solved:
  `{"load_case", "step", "steps", "iteration"}`, `load_case` null for the
  bolts' preload.
- **A heat conduction with radiation** has `radiation` while it iterates:
  `{"iteration", "max_iterations"}`.

A solve without such a loop has none of them, and its stages are as before.

Tests: `core.fea` (`nonlinear/steps.rs`, `contact/friction.rs`,
`thermal/conduction.rs`: every step, iteration and increment told),
`core.model_api` (`a_halved_load_step_shows_in_the_progress`),
`cli.simulation_nonlinear_whole_steps_reported` (the first load steps of a
reported lattice, each taken whole).

## Rubber in nonlinear studies

A material's `rubber` gives the law a nonlinear study calculates a body of
rubber or TPU by; with it, or without, a nonlinear study with large
displacements takes contacts that open and slide:

```json
{"cmd": "edit_material", "id": "seal", "properties": {"rubber":
  {"law": "mooney_rivlin", "c10": 0.35, "c01": 0.15, "max_stretch": 2}}}
{"cmd": "edit_material", "id": "strip", "properties": {"rubber":
  {"law": "yeoh", "curve": [[1, 0], [1.2, 0.5], [1.6, 1.1], [2, 1.5], [2.5, 2.1]]}}}
{"cmd": "edit_material", "id": "foot", "properties": {"rubber": {"shore_a": 70}}}
```

- **`rubber`** (whole; `null` takes it away): `law` (`neo_hookean`, the
  default, with `c10`; `mooney_rivlin` with `c10` and `c01`; `yeoh` with
  `c10`, `c20` and `c30`; MPa) and one of three: the constants, with
  `max_stretch` (above 1) when it is known how far they hold; `curve`, a
  tensile test's `[stretch, nominal stress in MPa]` points (the stretch the
  length over the undeformed one, the stress the force over the undeformed
  section), to which the constants are fitted; `shore_a` (20 to 95), from
  which a rough neo-Hookean stiffness follows (Gent 1958). `bulk_modulus`
  (MPa) is optional: left out, it follows from `poissons_ratio` when that is
  below 0.5, else it is 2000 MPa. Values that give no usable law are refused
  in words (`The rubber's values cannot be used: the Yeoh law takes the
  constants C10, C20, C30`).
- **No values are bundled**: no public source of them with a license that
  lets them be passed on was found, neither for a TPU 95A nor for a common
  sealing rubber.
- **The study**: nothing is set in it: each body whose material has a
  `rubber` follows it. Without a `youngs_modulus`, or a `poissons_ratio` below
  0.5, the material has its law's at a small stretch, which the other kinds
  of study calculate with.
- **Contacts** (`separating`, `frictionless`, `friction`) of a nonlinear
  study may slide far: they are paired anew as the bodies move. A body may
  be held by its contacts alone. Both `sides` with the same faces, or `itself`
  with a body in place of them: the body touches itself there. A static study's contacts are for small sliding
  and elastic materials.
- **Check**: rubber and these contacts need `large_displacements` and the
  solver `auto` or `direct`; a body of rubber cannot be in `plastic`. The
  `notes` say of rubber in a linear study that its results hold only for a
  small stretch, of a Shore A estimate that it is rough, of constants without
  `max_stretch` that the results cannot warn, of a printed rubber (class
  `fdm_plastic`) that its infill, walls and layers are not in the study, and
  of a body as soft as rubber without a law that it is calculated as linear
  elastic.
- **Results** (`simulation_results`): each of `nonlinear.steps` has
  `max_stretch` (`value`, `at`, `body`: the largest principal stretch of the
  bodies of rubber); `nonlinear.squeeze` lists each `displacement` support that
  moves its faces with its `direction` and `points` per step: `distance` (mm)
  and `force` (N, how hard it pushes that way), empty when the study has
  changed since; each case has its `contacts` as a static study's. `warnings`
  names a body stretched past its material's curve or `max_stretch`.
  `simulation_field` takes `stretch` (no unit; large displacements only) and
  the contact quantities. The report has the law, the fitted curve over its
  points, the stretch, the contacts and the force over the movement as a
  chart, in either unit system.
- **Limits**: no creep, relaxation, softening of the first stretches, heat
  or ageing; no pressure of a fluid behind a seal but one given as a load;
  no bolts.

| Query | Fields | Result |
|---|---|---|
| `rubber_fit` | `material` (an id of the design) or `rubber` (the object above, to try before a material has it; `poissons_ratio`), `units` (`metric`, the default: MPa; `imperial`: psi) | `law`, `title`, `source` (`constants`, `curve`, `shore_a`), `estimate` and `estimate_source`, `constants`, `shear_modulus`, `youngs_modulus`, `poissons_ratio`, `bulk_modulus`, `range` (the curve's lowest and highest stretch) and `holds_to` (null when not known), `deviation` (the largest from a point, a share of its stress), `measured` and `fitted` (`[stretch, stress]` points to draw), `unit`, and with a curve `laws`: each law's `deviation` or `problem` |

```json
{"query": "rubber_fit", "material": "strip", "units": "metric"}
```

Values that give no usable law are refused in the words of `edit_material`.
The Materials window's Rubber group tries what is typed with this query.

Materials files carry it (`rubber_law` and the others,
`docs/material-files.md`). Code: `core/model-leaves/src/material_rubber.rs`,
`core/model/src/simulation/rubber.rs`,
`core/model-api/src/simulation_rubber.rs`, `core/fea/src/rubber.rs` and
`sliding.rs`; the method and its verification: `core/fea/README.md`. Tests:
their own, `core/fea/tests/nonlinear/`, `simulation_rubber_tests` and
`cli.simulation_rubber_seal` (an O-ring squeezed into its groove by 25 %).

## Simulation: drop

A study of the kind `drop`, **Drop Test** in the app and named `DropTest1` when
no name is given, lets its bodies fall on a hard floor, or strikes them with a
hard ball, and solves what happens in time with their inertia.
`add_simulation_study` and `edit_simulation_study` take its settings as `drop`;
the whole object replaces the study's:

```json
{"cmd": "add_simulation_study", "kind": "drop", "bodies": ["Case"],
 "materials": [{"body": "Case", "material": "abs"}], "mesh": {"max_size": 3},
 "drop": {"height": 1000, "first": {"vertices": ["V{F1:side0|F1:side3|F1:top}"]}}}
```

| Field | |
|---|---|
| `height` or `speed` | what is fallen, in mm, or the speed at the impact, in m/s (at most 1000): the bodies', or the ball's. One of them is needed |
| `direction` or `first` | the way down as a vector, or the one face, edge or corner that hits first (`{"faces": […]}`, `{"edges": […]}`, `{"vertices": […]}`): the bodies fall square onto a face, and with their center of mass above an edge or a corner. Without either the way down is −Z. What cannot hit first, because another part of the bodies is lower then, is refused by the solve |
| `friction` | the coefficient on the floor and between bodies without a contact of their own; 0.3 |
| `ball` | `{"mass": kg, "diameter": mm, "at": {"faces": […]}, "point": [x, y, z], "direction": [x, y, z]}`: a hard ball flies into the bodies, which rest. `mass` is needed, and `at` (a face, an edge or a corner, hit in its middle) or `point`; with a face, `point` chooses the place on it. Without `diameter` it is a steel ball's, without `direction` it flies square into the surface. A struck study may have supports, and has a floor only when `direction` or `first` is given |
| `time` | the time solved, in s; without it, it is found from the size, the speed and the materials, and the solve ends when the impact is over |
| `mass_scaling` | a time step in s: elements that need a shorter one are made heavier. Without it no mass is added |
| `frames` | the moments kept, 1 to 400; 40 |
| `bodies` | what a body does past its elastic limit where that is not its material's own: `{"body": uid}` with `elastic: true`, or `tangent_modulus` (MPa, and `yield_strength` when not the material's), or `curve` (`[[strain, MPa], …]`); `breaking_strain` or `never_breaks: true`; `rate: {"coefficient": C, "reference": 1/s}`, by which the yield stress grows with the speed of straining (`1 + C ln(rate / reference)`) |

**Materials.** Every body needs its density. A body yields along its material's
`stress_strain_curve` and breaks at its `elongation`; a material without a
curve is calculated as elastic, one without an elongation as never breaking,
and the effect of the speed of straining is left out unless `rate` gives it.
`simulation_check` says each of these in its `notes`, and
`simulation_studies` has them as `drop_bodies` (`name`, `law`: `elastic`,
`bilinear` or `curve`, `from_material`, `breaking_strain`,
`breaking_from_material`, `rate`, and `problem` when the law cannot be used).

**Contacts** are those of a static study: bonded, or touching with friction.
Bodies without one touch each other with the study's `friction`. Loads and load
cases are not used, beams, shells and bolts refused; a falling study with a support is
a problem of the check, since a held body does not fall.

**How long it takes** is told before the solve: `simulation_mesh_estimate` has
`solve`: `end` (s), `automatic`, `step` (s), `steps`, `linear_elements`,
`seconds` and `in_words` ("12 min"); null for other studies. The step follows
from the sizes the mesh is expected to have, its finer places included, and from
`mass_scaling`; `steps` and `seconds` are for all of `end`. Without `time`
`automatic` is true: the solve ends sooner when the impact is over, so they are
a cautious upper estimate, and `in_words` says "up to about 12 min, if the
whole planned time is solved". The clock is an estimate and no limit. It is a
forecast from the study's settings and stays the same after a solve; what the
solve took is in its results.

**The results** (`solve_simulation_study`, `simulation_results`) have
`"analysis": "drop"` and `drop`:

- `end`, `planned` (the time that would have been solved; the solve ends
  earlier when the impact is over), `automatic`, `touched` (the first moment
  of contact, null for none), `touching_at_end`, `steps`, `shortest_step`,
  `seconds` and `estimated_seconds`;
- `highest_stress`: the highest von Mises stress of the whole time with `value`,
  `at`, `body` and `time`: at each place that of the most stressed element
  around it. A chosen moment shows the mean of those elements, which is lower;
- `bodies`: for each `name`, `mass` (kg), `highest_stress`, `yield_strength`,
  `tensile_strength`, `passes_yield_strength`, `passes_tensile_strength`,
  `plastic_strain`, `yielded_by` (the first moment kept at which it has
  yielded, null for one that has not), `permanent_displacement`,
  `deceleration` (g, of its center of mass), `broken_elements`, and how it was
  calculated (`elastic`, `breaks`, `follows_strain_rate`);
- `largest_displacement`: the largest of the moments kept, `value` (mm) and
  `time`, null when nothing moves;
- `floor_force`, `ball_force` (N): the highest with its `time`, null for none;
- `curves`: `times` with `floor_force`, `ball_force`, `support_force`,
  `decelerations` (by body) and `energies`;
- `energies` at the end (J): `motion`, `elastic`, `plastic`, `wave_damping`,
  `floor`, `friction`, `contact`, `gravity` and `missing`. `energy_error` is the
  largest share that was missing at any time: the solve's check of itself;
- `mass` and `added_mass` (kg); `times`, the moments kept.

`warnings` says in sentences what yields, breaks or passes its tensile
strength, that a body calculated as elastic passed its yield strength, that
nothing was touched or that the time was too short, more than 5 % of missing
energy, and the mass that mass scaling added.

The load cases are `Highest stress` (each place's own highest over the time)
and `End`. `simulation_field` and `simulation_results` take `time` (s) for the
nearest kept moment; the field then has `time` and `end`, its deformation drawn
at its true size, and the elements broken by then are gone from the surface.
The quantity `permanent_displacement` is the shape the bodies are left with.
A probe (`at`) has `over_time`: `displacement`, `von_mises` and
`plastic_strain` at each moment kept. `solve_simulation_study` writes the
moment `time` to its `vtk` file. The report has the fall, the bodies, the
energies and the forces over time.

**What the two queries give by the kind of study.** `simulation_results` gives
the load cases' numbers of a static study; flow, propeller, wind turbine, pump, aircraft and
vibration studies give their own numbers instead, a thermal study over time its
probes' curves, and a drop study its forces, decelerations and energies over
time. `simulation_field` colors the bodies by a result; for an airflow study by
the pressure or the air's speed, also in a plane, for a thermal study over time
at a chosen time or by when a temperature is reached, for a vibration study at
a frequency and a phase, and for a drop study at a chosen time or by the shape
it leaves.

Sections and iso-surfaces still show broken elements. The method, its limits
and its measured cases: [core/fea](../../../fea/README.md), "Impact". Code:
`core/fea/src/impact/`, `core/model/src/simulation/drop.rs`,
`core/model-api/src/simulation_drop.rs`. Tests: `core/fea/tests/impact/`,
`drop_tests.rs`, `simulation_drop_6432_tests`, `cli.simulation_drop` and `ui-simulate-drop`.

## Simulation: what is drawn over results

- **Places of the glyphs** (`simulation_glyphs`): the places on a support's or
  a load's faces are spread evenly by area, four to twelve on its faces in each
  body together, a larger face more of them and a small one at least one. A load's
  arrows each stand for an equal piece of the face, so a rectangle has them in
  rows; a held face has its symbols at its corners (where its border turns by
  more than 30 degrees) and at its middle first, then between them. Of more
  than 16 held faces each has its middle alone, and of more than 48 faces the
  largest 48 have places.
- **A support or a load that is not in the study yet**: `simulation_glyphs`
  takes `support` or `load`, one of either in its file form, and draws it as if the
  study had it, its arrows as long as its value makes them among the study's
  others. `replaces` names the support or load it stands in for; left out, it
  is one more. Nothing changes. Refused: both at once, and a `replaces` the
  study does not have.

  ```json
  {"query": "simulation_glyphs", "study": "Bracket", "replaces": "Force1",
   "load": {"name": "Force1", "faces": ["F1:top"], "type": "force", "force": [0, 0, -400]}}
  ```

- **Over the results**: `simulation_field` takes three more, each answered
  only when asked for:

| Field | Takes | Answers |
|---|---|---|
| `mesh_edges` | true: the edges of the solid elements' outside faces | `mesh_edges`, two vertex numbers a line |
| `grid` | a size in mm, above zero: lines where the planes x, y and z = every whole multiple of it cross the undeformed bodies' surfaces | `grid`, two vertex numbers a line |
| `glyphs` | true: the study's supports and loads (of the load case shown), where the drawn shape has their places | `glyphs`, as `simulation_glyphs` gives them |

  The lines' own vertices come after the surface's in `points` and `values`, in the same
  order at every `scale`, so that a view that moves the vertices moves the
  lines. `min` and `max` stay those of the surface. Behind a `section` the lines
  are cut with the bodies, and the cut face has none. A result `beside` has
  its own lines and glyphs. A place more than 2 % of the bodies' box off the
  mesh (a remote load's point) stays where it is. A grid of more than 600
  planes is refused: "the grid size is too small for these bodies: give a
  larger one". Diagrams of members have no `mesh_edges`, and their `grid` is on
  the bodies. Flow studies (propeller, wind turbine, pump, airflow, aerodynamics) take none of
  the three and leave them out. Where a drop study's elements broke, the lines
  are on the surface that is left.

  ```json
  {"query": "simulation_field", "study": "Bracket", "quantity": "von_mises",
   "mesh_edges": true, "grid": 10, "glyphs": true}
  ```

Code: `core/model/src/simulation/glyph_places.rs`,
`core/fea/src/surface_lines.rs`, `simulation_overlays.rs`. Tests: the
modules' own, and `cli.simulation_glyphs_sections`.

## Simulation: nearly incompressible materials

A static, thermal stress, nonlinear, vibration or drop study with a body
whose material has a Poisson's ratio of 0.45 or more has a note in Check
(`simulation_check`'s `notes`) and in the results' `material_notes`: its
principal stresses and stress components are not reliable. At four elements
to a quarter turn the largest principal stress reads 5 % too high at 0.45,
33 % at 0.49 and 71 % at 0.495, and with a rubber's ratio of 0.4995 and more
many times too high. The von Mises stress (within 1 %) and the displacements
(within 0.2 %) are reliable. A linear study's rubber has the note beside the
one that its stiffness is that of a small stretch: the one is about the size
of the strain, the other about which stresses to read. A beam or a shell has
no such note, and neither has a nonlinear study's rubber. Code:
`core/model/src/simulation/incompressible.rs`. Tests: its own and
`simulation_wood_tests`.

## Simulation: what the numbers leave out

`method_notes` (an array of texts, empty for none) in the answers of
`solve_simulation_study` and `simulation_results` says what a study's
supports, bolts and thermal conditions leave out of its numbers, where the
numbers are read: the Results panel and the report show it with
`material_notes`, and a fatigue study has its static study's among its
`warnings`.

- A `pin` that holds radially also pulls on its faces, where a real pin only
  presses: beside it the largest stress of a lug was 70 % too low (static,
  thermal stress and nonlinear studies).
- A `connector` on a whole face much larger than its head, and the thread's
  higher stress of a library fastener: as Check's `notes`.
- The modes that move across a `frictionless` support (modal, buckling and
  vibration studies): as Check's `notes`.
- `radiation`: each face sees only the surroundings, so fins, channels and
  cavities get warmer than shown, their rise up to about twice as large
  (thermal and thermal stress studies).
- A `temperature` held at edges or vertices only: the heat through it has no
  area, and the bodies get the hotter the finer the mesh is. Also a note of
  Check.

Code: `core/model/src/simulation/left_out.rs`, `simulation_method_notes` in
`core/model/src/document/simulation.rs`. Tests: its own and
`simulation_wood_tests`.

## Simulation: cooling

The kind `cooling` gives the temperatures of bodies that give
their heat to still or moving air: heat sinks, cases, boards, with or without a
fan. It takes no support, load or mesh; `mitcad-flow` solves the air and the heat
in cells ([its README](../../../flow/README.md), "Cooling"). Each body's material
needs its `thermal_conductivity`. Without a name it is `Cooling1`, `Cooling2`, ….

`add_simulation_study` and `edit_simulation_study` take `cooling`; the whole
object replaces the study's, and a value left out takes its default:

| Field | Meaning | Default |
|---|---|---|
| `ambient` | the surrounding air's temperature, °C; walls and things around have it too | 20 |
| `height` | above the sea, m; thins the air | 0 |
| `wind` | `{"direction", "speed"}`: where it blows to, any length, and m/s | none: still air |
| `down` | where things fall to, in the design; warm air rises the other way | `[0, 0, -1]` |
| `heat` | the bodies that are heated: `{"body", "power"}` (W, made evenly in it) or `{"body", "temperature"}` (°C, held) | none |
| `emissivities` | `{"body", "emissivity"}`, 0 to 1 | 0.2 for metals, 0.9 for the rest |
| `fans` | `{"name", "face", "curve", "inward"}`: a flat face the fan blows through, its curve as rows of flow (m³/h) and pressure (Pa) with the flow rising, or in its place `"study"`, a [fan study](#simulation-fan-performance) that gives it; it blows out of the face unless `inward` | none |
| `vents` | `{"name", "face", "open"}`: a flat face with holes and its open share, above 0 to 1 | none |
| `detail` | `quick`, `normal`, `fine`: 40, 64 or 100 cells across the bodies' middle dimension | `normal` |
| `cell_size` | the cells at the bodies, mm, in place of `detail` | none |

```json
{"cmd": "add_simulation_study", "kind": "cooling", "bodies": ["Case", "Chip"],
 "cooling": {"ambient": 30, "heat": [{"body": "Chip", "power": 12}],
             "fans": [{"name": "Fan", "face": "F1:side1", "curve": [[0, 25], [36, 0]]}],
             "vents": [{"name": "Grille", "face": "F1:side3", "open": 0.6}]}}
```

A `body` is a uid or a name. A body the study has in several places takes
`occurrence` in `heat`, `fans` and `vents`: a heat without one is every
placement's, a face without one the first's. Fans and vents are laid into the
case's wall as it is modeled, closed: the study opens the wall there. Cooling on
another kind of study is refused, and changing the kind drops it. Bodies that
touch pass heat on as one piece.

**Check** (`simulation_check`) names a body without a conductivity, a fan's or
vent's face that is on none of the study's bodies, a study that nothing heats,
and a wind too fast.

**What it will take.** `simulation_cooling_estimate` `{study, gpu, cooling}` lays
the cells out without solving, with `cooling` in place of the study's (which
stays as it is): `cells`, `cell_size` (mm), `cells_across`, `memory` (bytes),
`device`, `seconds` (the longest solve, from the last cooling on the same kind of
device since MitCad was started; null before one), `power` (W), `area` (mm²),
`height` (mm), `expected_warmth` (K, by a hand's rule, not a result), `warnings`
(walls under two cells, gaps under four, that it is not checked) and `limits`.

**Solving.** `solve_simulation_study` without `load_case`; `gpu` false keeps it
on the CPU. It ends when the temperatures have settled (the last two changes under
0.5 % of the warmth, what may still come under 1 %, the heat given within 1 % of
the heat made), at the latest after the air has had time to pass the bodies 160
times. Stopped, it keeps what there is once the air has passed 8 times, and
nothing before that; a stop while the cells are laid out ends it there. A
prepared solve's progress has `cooling`: `travel`, `seconds_left` (at most) and
`highest` (°C so far). `vtk` names a `.vtm` file; the cells' boxes and the
surface, with `temperature`, are written beside it. The results folder keeps
`<key>.cooling` files. The key follows the study's values, the bodies' shapes and
places, and what they conduct and radiate.

**Results.** `simulation_results` has `analysis` `cooling` and `cooling`:

- `highest` (°C), `thermal_resistance` (K/W: the highest warmth over all the heat
  given), `power`, `to_air`, `radiated` (W), `balance` (heat given over heat made,
  less 1), `change` (between the last two windows, over the warmth), `ambient`;
- `bodies`: `body`, `heated` (`power`, `temperature`, `no`), `highest`, `mean`
  (°C), `power` (W made, or what keeps it at its temperature), `to_air`,
  `radiated`, `to_bodies` (W passed on to bodies it touches), `thermal_resistance`;
- `faces`: `body`, `face` (null when the design changed since), `area` (mm²),
  `mean` (°C), `to_air`, `radiated` (W), `coefficient` and
  `coefficient_with_radiation` (W/(m²·K), over the surrounding air; null where the
  face takes heat from air it is warmer than);
- `fans` and `vents`: `name`, `flow` (m³/h; a fan's the way it blows, a vent's out
  of its face) and `pressure` (Pa). A fan's two numbers are its operating point;
- `checked`, `settled`, `ended`, `travel`, `rayleigh`, `wind`, `reference_speed`,
  `cells`, `cell_size`, `cells_across`, `device`, `seconds`, `history` (`travel`,
  `highest`, `to_air`, `radiated`).

`warnings` and `limits` are beside it, in words. **`checked` is false for every
result today:** the comparison with measured heat sinks has not run. It will be
true only for heat sinks in still air like the measured ones.

With `at`, `probe` has the `temperature` there, in the air or in a body, and in
the air `velocity`, `air_speed` (m/s) and `pressure` (Pa).

**Pictures.** `simulation_field` takes `temperature` (°C, the default),
`air_speed` and `pressure`; `section` adds a plane, for the temperature through
the bodies too. `simulation_flow_lines` gives each line's `temperatures` beside
its `speeds`. Both show the mean of the last window; `moment` `last` is refused.

**In a thermal study.** `use_simulation_cooling` `{name, thermal, radiation}`
gives the thermal study `thermal` a convection for each face with a coefficient,
named `Cooling1 air 1` and on, with the surrounding air's temperature. What the
face radiates is counted in it unless `radiation` is false: the thermal study
then needs a radiation of its own. A second use replaces the first's; other
conditions stay. One undo step. It answers `study`, `conditions`, `replaced`,
`faces` and `left_out` (faces as warm as the air, warmed by it, or of a body the
thermal study does not have), and is refused while the results are out of date.
A face of a body in several places gets the mean by area.

```json
{"cmd": "use_simulation_cooling", "name": "Cooling1", "thermal": "Heat"}
```

**Limits**, also in the results and the report: the temperatures at the end, not
the time it takes; the air's viscosity, conductivity and density are the
surrounding air's; joints without resistance; surfaces radiate to the
surroundings only, not to each other or inside a case; eddies smaller than the
cells are left out; a fan blows evenly and straight; walls and gaps thinner than
the cells are not seen as they are. Results cannot be kept and compared, and a
parameter's range is not solved.

Code: `core/model/src/simulation/cooling.rs`,
`core/model/src/document/simulation_cooling.rs`,
`core/model-api/src/simulation_cooling.rs`. Tests: `core.flow`, `core.flow_gpu`,
`core.model` (`simulation::cooling_tests`), `core.model.analysis`
(`cooling_study_tests`), `cli.simulation_cooling`.

## Simulation: the load steps kept so far

While a nonlinear study is solved, `simulation_results` and
`simulation_field` answer with the load steps it has kept so far when they
are asked for them with `so_far`:

```json
{"query": "simulation_results", "study": "Pull", "so_far": true}
{"query": "simulation_field", "study": "Pull", "quantity": "von_mises", "so_far": true}
```

- **`so_far`** (default false) changes the answer only while a nonlinear study
  is being solved and has kept a load step. Otherwise, and without it, the
  queries answer as ever: from the study's last results, or `solved` false.
- The answer is as a solved study's, with the steps so far as its `cases` and
  `nonlinear.steps`, and has `so_far` itself: `steps`, how many were kept, and
  `load`, the load factor of the last one. `nonlinear.completed` is false and
  `nonlinear.stopped` null.
- `simulation_field` shows the last kept step unless `load_case` names another
  one, and its `so_far` has `shown` too, the load factor of the shown step.
- When the solve ends its results take the steps' place, without `so_far`; a
  solve that is canceled or fails leaves none.

```json
{"solved": true, "so_far": {"steps": 3, "load": 0.3},
 "nonlinear": {"completed": false, "stopped": null, "steps": [{"name": "Step 1", "factor": 0.1}]}}
```

Code: `core/fea/src/kept_steps.rs`, `core/model/src/simulation/live_steps.rs`.
Tests: `core.model` (`the_kept_steps_are_seen_while_it_is_solved`),
`core.model.analysis` (`a_study_being_solved_answers_with_its_kept_steps`).

## Simulation: bodies taken off a study

`edit_simulation_study` with `bodies` takes the settings of each body the study
has no more off it in the same undo step, unless the command gives that part of
the study itself. Its answer names them in `settings_off`, which is left out
when none went:

```json
{"cmd": "edit_simulation_study", "name": "Bracket", "bodies": ["F1.b0"]}
```

```json
{"name": "Bracket", "settings_off": [
  {"body": "F2.b0", "body_name": "Lid", "setting": "material"},
  {"body": "F2.b0", "body_name": "Lid", "setting": "bolt", "name": "Bolt1"}]}
```

| Query | Fields | Answer |
|---|---|---|
| `simulation_bodies_off` | `study`, `bodies` as `edit_simulation_study` takes them | `settings`, the same rows for what would go; nothing changes |

| `setting` | What goes |
|---|---|
| `material` | the body's row in `materials` |
| `mesh_size` | the body in the `bodies` of `mesh.local`, and the whole size when it names nothing else |
| `plastic` | the body's row in `nonlinear.plastic` |
| `drop_law` | the body's row in `drop.bodies` |
| `beam`, `shell` | the body's row in `idealisations` |
| `thermal_condition` | the body in the condition's `bodies`, and the condition when it names nothing else; `name` is the condition's |
| `kept_body` | the body in `topology.keep_bodies` |
| `contact` | the contact whose `itself` it is; `name` is the contact's |
| `bolt` | the bolt whose body it is; `name` is the bolt's |
| `aircraft_part` | the body in a surface, a control surface (`name`) or the fuselage (no `name`); a control surface without its ends and its hinge goes with its last body |
| `heat` | the body's row in `cooling.heat`, its power or its held temperature |
| `emissivity` | the body's row in `cooling.emissivities` |

A body the study has in several placements keeps what names the body alone until
the last placement goes; a kept body, a bolt, an aircraft's part or a heat that
names a placement goes with that placement, and its row has the `occurrence`. A
heat's placement is the one `bodies` names: a heat with an `occurrence` also goes
when `bodies` then gives its body without one. Supports, loads, contacts on faces, sizes on
faces, edges and vertices, and a cooling study's fans and vents stay, and
`simulation_check` says what they no longer find.

A setting that a command gives for a body the study does not have is refused,
with the body's name: `Bracket: body Lid has a material but is not in the
study`.

Code: `core/model/src/simulation/bodies_off.rs`, `simulation_bodies_off.rs`.
Tests: `bodies_off_tests.rs` and `simulation_bodies_off_7014_tests`.

## Simulation: the lightest shape and print

Both optimizations also take the target `lightest`: the least material that
carries the loads with a wanted safety factor, instead of the stiffest shape
or print of a given volume or mass.

```json
{"cmd": "edit_simulation_study", "name": "Arm",
 "topology": {"target": "lightest", "min_safety_factor": 2, "max_displacement": 0.5}}
{"cmd": "edit_simulation_study", "name": "PrintStrength1",
 "infill": {"target": "lightest", "min_safety_factor": 2, "wall_loops": [2, 4]}}
```

| Field | Value | Left out |
|---|---|---|
| `target` | `"lightest"` in `topology`; in `infill` `"lightest"` or a mean infill density in % | the share of the volume or the mass; the study's infill density |
| `min_safety_factor` | above 0: the lowest safety factor of every load case; a print's material and layer adhesion both | 2 with `lightest` |
| `max_displacement` | above 0, mm: how far the loaded faces may move in any load case; only with `lightest` | not limited |

A study without `target` means what it meant before, and an old design opens
and solves the same. Refused in words: `lightest` in `topology` with a
`volume_fraction` or a `mass` ("the target Lightest finds the volume itself")
or with `verify` false ("always checks the shape"); `max_displacement`
without `lightest`; in `infill` `min_safety_factor` without it. Check names
supports and loads on edges and vertices: the shape is checked as a body,
which is held and loaded on faces. The other settings are those of "Topology
studies" and "Simulation: an optimized infill".

**The method** (`core/fea/README.md`, "The lightest shape and the lightest
print"):

- the volume is made least with the highest stress of every load case under
  the yield strength over the factor, and the loaded faces' movement under
  its limit, by the method of moving asymptotes;
- **the body decides**: after each optimization the shape is meshed and
  analysed as a body, and the print as it is printed, with its zones' surfaces
  on the study's mesh. When that misses what is wanted, the limits are
  tightened by the ratio, when it has clearly too much they are loosened, and
  the optimization goes on from the design it has. In each round a print's
  zones are also made evenly denser or lighter and analysed again, at most
  four times, until its factor is between the wanted one and 5 % over it; a
  shape's surface grows where the body's own stress is over the limit and
  shrinks where it is under it, in at most eleven steps with an analysis each,
  and is made evenly thicker when it still does not hold. A shape's factor can
  jump where a thin member gives way: when one less than 3 % lighter does not
  hold, the search ends with the lightest that does, also with more than 5 %
  to spare. At most five rounds;
  done when the lightest that held has that factor (and a print was nearly
  right as it was optimized), or when a round found nothing lighter. The lightest design that held is the result;
- a shape's factor is judged outside the kept regions, whose material the
  optimization cannot change; the lowest inside them is given beside it;
- a print is looked for with every wall loop count of the range: with the
  least infill that holds, its zones never weaker than their places need. The
  lightest whole part is taken, its shell included;
- the shape's body is then analysed for buckling on the check's mesh, in each
  load case.

`max_iterations` is of the first round; a later one takes at most half as
many. A shape's first round takes up to as many again while its design still
changes.

**When nothing holds** the solve stops with an error: `the whole design space
does not carry the loads: its lowest safety factor is 1.4 of the 2 wanted; …`
or `the densest print allowed does not carry the loads: …`, and with a
displacement that decides `… moves too far under the loads: 0.8 mm of the
0.5 mm allowed; …`.

**Results.** `simulation_results` has `lightest` in `topology`, and in
`printed.optimised` for a print; it is null for the other targets:

```json
{"holds": true, "end": "found", "mass": 0.042,
 "safety_factor": 2.04, "material_safety": null, "layer_safety": null,
 "kept_safety_factor": 1.6, "displacement": 0.11,
 "wanted": {"safety_factor": 2, "max_displacement": 0.5},
 "rounds": [{"round": 1, "iterations": 96, "settled": true, "share": 0.23, "even": false,
             "chosen": false, "holds": false, "mass": 0.04, "safety_factor": 1.9, "…": "…"}],
 "buckling": [{"load_case": "Load case 1", "multiplier": 14.2, "no_multiplier_up_to": null,
               "at": [30, 4, 12], "below_wanted": false, "error": null}],
 "messages": [{"id": "end", "level": "success", "text": "the shape holds: …"}]}
```

(The numbers show the form only.)

- `holds`: whether the result's own body or print holds what is wanted. A
  result that does not is kept and usable, but its message says so and never
  calls it the lightest.
- `end`: `found`; `rounds` (it holds with more than 5 % to spare after the
  last round); `least` (the lowest infill with the fewest wall loops already
  holds, so the print settings decide and not the loads); `not_held`;
  `stopped` (cancelled).
- `mass`: a shape's in kg (null with bodies of different or unknown
  densities), a print's in g. `safety_factor` is the lowest, for a print the
  lower of `material_safety` and `layer_safety`.
- `rounds`: each round's design; `share` is that of the design space, or the
  mean infill (0 to 1); `even` marks a print of one infill density everywhere,
  which a print's search starts from; `error` instead of the numbers when a
  shape could not be analysed.
- `buckling` (a shape's): how many times its loads each load case can take
  before a member gives way sideways, and where that mode moves the most;
  `no_multiplier_up_to` when none was found up to there. A multiplier below
  the wanted factor is a warning in `messages`: a larger smallest member makes
  thicker members. Buckling is not a limit of the optimization.
- `messages`: `id` `end`, `not_settled`, `buckling` or `estimate` (a print's
  infill strength is an estimate), each with its `level` (`success`,
  `information`, `warning`), its `text` and, for buckling, the `load_case` and
  `at`.
- `topology.history` has each iteration's `round`, null with other targets.
  `topology.notes` says with every target when the iterations ended before the
  design settled (`status` `iteration_limit`): more iterations may find a
  better one.
- For a print besides: `own` (the study's own print settings, in the form of
  `uniform`, which is the lightest print of one infill density that holds),
  `less_than_own` and `less_than_uniform` (how much less plastic, 0 to 1).
  `tried` has two more outcomes: `too_weak` (does not hold even at the highest
  infill; its mass there and its factors) and `not_lighter` (even with the
  lowest infill no lighter than a count that holds).

**Progress and cancel.** While it runs, the solve's progress has `lightest` in
`topology`: `{"round", "rounds", "step", "mass", "safety_factor",
"checked_safety_factor"}`, `step` being `optimise`, `check` or `buckling`; and
in `infill`: `{"round", "rounds", "mass", "safety_factor"}`, round 0 being the
prints of one infill density. A cancelled search keeps the best design it
analysed, and the design it was at when none was.

The report has a part on the lightest shape or print with its numbers beside
the wanted ones, the rounds, the buckling and, for a print, every wall loop
count tried, in metric and inch units. Results format 18.

Limits: it finds a light structure, not a proven least one; the analysis is
linear; the loads and the factor are only as good as what is given. A shape
made a body with `make_simulation_topology_body` can then be given a print
strength study.

Code: `core/fea/src/topology/lightest.rs`, `lightest_shape.rs`,
`infill/lightest.rs`, `core/model/src/simulation/lightest.rs`,
`core/model-api/src/simulation_lightest.rs`. Tests: `core.fea.lightest`
(in parts; `core/model-tests/lightest`: closed solutions), `core.model`
(`lightest_tests.rs`: the file form, refusals, buckling), `core.fea.rest` (the
search's steps, the results file), `cli.simulation_lightest`,
`cli.simulation_lightest_print`, `cli.simulation_lightest_reopened`,
`cli.script_round_trip.simulation_lightest_settings` (both studies through a
script), `ui-simulate-lightest`.

## Simulation: whose results they are

The session keeps results by the study they were solved for, not by its
name: the results of every kind of study, the load steps of a nonlinear
study while it is solved, the mesh of `mesh_simulation_study` and
the range of `solve_simulation_range`. `simulation_studies` gives each study's
`identity`, a whole number:

- It is given when the study is added, copied or read from a file, stays
  through `edit_simulation_study` (`new_name` too), `undo` and `redo`, and is
  given to no other study of the session. No file has it: a design opened
  again has other numbers.
- A study added under a deleted study's name has another `identity` and none
  of the deleted one's results; `undo` brings those back with their study. A
  solve that ends after its study was deleted leaves its results to that one.
- A study added or copied in this session is `solved: false` before its first
  solve, also with `cache` and results of the same inputs in the folder:
  `solve_simulation_study` with `cache` takes those (`from_cache: true`). The
  studies of an opened design read theirs with `cache` as above.

Code: `core/model/src/simulation/study_identity.rs`,
`Document::readable_results`. Tests: `core.model.analysis`
(`a_study_made_again_or_copied_starts_without_results`,
`a_study_made_again_starts_without_the_deleted_ones_results`).

## Linked wings

A surface of an `aerodynamics` study can take its shape from a **Wing** or a
**Wing Structure** of the design instead of having it read off its bodies: the
study then flies the wing as it is evaluated, whatever it is made of.

```json
{"cmd": "edit_simulation_study", "name": "Aircraft1", "aerodynamics": {
  "surfaces": [{"name": "Wing", "role": "wing", "mirror": true, "wing": "Wing Structure1"},
               {"name": "Tailplane", "role": "tailplane", "bodies": ["Tail"]}],
  "controls": [{"name": "Elevator", "kind": "elevator", "surface": "Tailplane", "from": 0, "to": 1, "hinge": 0.7}]}}
```

`wing` is the uid or the name of the feature, or `{"feature", "occurrence",
"controls"}`: `occurrence` is the path to the placement of its component (the
first one when left out), `controls` false leaves out the control surfaces of
the Wing Structure. The study keeps it in that second form. A feature that is no
wing is refused (`Wing: what it is linked to is no wing`). A surface without
`wing` is read off its bodies as before; so is every imported or directly
modelled wing.

**The shape.** The stations are the wing's own: the root, every section with
its chord, its place by sweep and dihedral, its twist and its airfoil, and
places between them where a chord distribution bends the edges. An open rib
structure has the outer shape of the wing it is made in. `forward` and `up` are
the wing's when the study does not give them. `stations`, `section` and
`section_source` of the surface go on top as for any other.

**The control surfaces.** Those of a Wing Structure are the aircraft's, by
their names, with their ends along the span and their hinge axis: an `aileron`
on a wing or a tailplane; a `flap` on a wing, which on a tailplane is the
`elevator`; on a fin every one is a `rudder`. One of the study's `controls` with
the same `surface` and `name` takes the place of the wing's value by value: the
`from`, `to` and `hinge` it leaves out stay the wing's. One of another name is
added and needs all three.

**What is approximated** is told in the surface's `notes`:

- a wingtip counts by its outline seen from above, with the last section's
  airfoil; one that reaches less than 2 % of the half span past the last
  section is left out;
- a wingtip that rises out of the wing's surface by more than half its reach, a
  winglet, is left out: what it does to lift, drag and stability is not counted;
- a hinge that follows no one share of the chord counts at the middle of its
  two ends, and a control surface's neutral angle is not counted.

A wing that begins beside the plane of symmetry goes on to it with its root's
section.

**The mass.** The bodies that are the wing now join the study: the parts of the
Wing Structure, and the Wing's own body only where the design keeps it as a
physical one (`source_use`). Each counts once with its own material. The wing a
structure is made in, the outlines and the stock that parts are cut from, and
the other half of a wing with both halves in the design are not counted beside
them. With one half in the design `mirror` counts it a second time as its mirror
image; without it the notes say that the other half flies and weighs nothing.
With both halves `mirror` changes nothing. `mass`, `center_of_gravity` and
`added_masses` of the study go before what is counted, as always. A structure
that changes, one with more ribs too, needs no edit of the study.

`simulation_surfaces` gives each surface's `linked`: null, or `feature`, `name`
and `type`, `occurrence`, `controls`, and `bodies`, those that weigh as this
surface now.

**What follows a change.** The results are `current: false` after a change of
the wing, its structure and control surfaces, a part's material or the
placement, and current again when it is undone. `simulation_surfaces`,
`simulation_flight` and `simulation_flight_modes` always have the wing as it is;
solving again brings the results after it. A link to a wing that is deleted
stays in the study, and `simulation_check` names it (`Wing: the wing it is
linked to is gone`); a suppressed or failed one is told too. A surface that has
a Wing Structure's parts as its `bodies` cannot be read off them: the message
says to link it.

**Two structures of one wing.** `wing_structure_comparison` puts two Wing
Structures side by side:

```json
{"query": "wing_structure_comparison", "structures": ["Wing Structure1", "F7"]}
→ {"same_shape": true,
   "structures": [{"uid": "F2", "name": "Wing Structure1", "wing": "Wing1", "parts": 10, "rib_count": 8,
                   "spar_length": 1402.5, "volume": 143000, "mass": 0.062,
                   "center_of_gravity": [12.1, 9.8, 310.4], "inertia": [[…], …], "notes": []}, …],
   "change": {"parts": 0, "rib_count": 0, "spar_length": 0, "volume": 48000, "mass": 0.0077,
              "center_of_gravity": [1.2, 0.1, -9.7]},
   "notes": ["Both are made to the same outer shape: in the air they are the same wing, and only their mass and balance differ."]}
```

`same_shape` compares the evaluated wings without the names of their sections;
`change` is the second less the first. Lengths are in mm, volumes in mm³, masses
in kg, `inertia` in kg·mm² about the center of gravity along the design's axes;
of the bodies the structures have, each once. `notes` of a structure name the
parts without a material, which count as steel. To compare how the aircraft
flies with each, link the study to one, solve it and keep the result
(`keep_simulation_result`), link it to the other and solve again:
`simulation_comparison` has both.

A wing's values as parameters for formulas are [Measured
Parameters](construction-measure.md#measured_parameter).

Code: `core/model/src/simulation/linked_wing.rs` (the shape),
`core/model/src/document/linked_wings.rs` (the bodies, the key),
`core/model-api/src/wing_comparison.rs`. Tests: the unit tests of the first
(stations, halves, tips, a fin, control surfaces) and of the last,
`core.model.features-construction` (`measured_wing_7785_tests.rs`: the link
through the commands), `cli.wing_aircraft_link` (real kernel: stations and
control surfaces against the design, one half against both, mass and balance
under a material alone, results out of date, Test Flight, two structures),
`aircraft_link` in app.unit.

<!-- unfinished: loudspeaker -->
## Simulation: loudspeakers

A study of kind `loudspeaker` (Loudspeaker in the app) works out how a
loudspeaker in the design sounds: its box, the air and the walls inside it, the
sound around it and its crossover. The bodies are the box's panels, braces and
port tubes, the drivers' bodies and any damping material. A driver or a passive
radiator is a component with driver data ([Driver
data](linked-designs.md#driver-data-of-components)), whose cone's faces are named there. Box
Response needs no solve: it follows the design at every change. The rest is
solved by `solve_simulation_study`.

```json
{"cmd": "add_simulation_study", "kind": "loudspeaker", "name": "Loudspeaker1",
 "bodies": ["Shell", {"body": "Frame", "occurrence": "Woofer:1"}, "Wool"],
 "loudspeaker": {
   "ports": [{"name": "Port 1", "mouth": {"body": "Shell", "edges": ["E{F4:side(c1)|F2:end}"]},
              "parameter": "PortLength"}],
   "damping": [{"body": "Wool", "material": {"type": "wool"}}],
   "ways": [
     {"name": "Low", "drivers": ["Woofer:1"],
      "filters": [{"kind": {"type": "low_pass", "order": 2, "frequency": 2500}}]},
     {"name": "High", "drivers": ["Tweeter:1"],
      "filters": [{"kind": {"type": "high_pass", "order": 2, "frequency": 2500}},
                  {"kind": {"type": "level", "reduction": 4}}]}]}}
```

`loudspeaker` in `add_simulation_study` and `edit_simulation_study` is the
whole of the study's values; what is left out takes its default:

- `ports`: `name`, `mouth` (`body` and the closed chain of its `edges` around
  the opening; the study closes it), and optionally `inner` (the rim of the
  inner end, needed by a port that bends), `length` (mm, in place of the one
  found) and `parameter`, the design's parameter that is the port's length.
- `damping`: the bodies that are damping material, each with a `material`:
  `wool`, `foam`, `felt`, or `other` with its `flow_resistivity` (N·s/m⁴).
- `ways`: the crossover, by driver group. Each has a `name`, its `drivers`, `series` when they are
  joined one after another, `filters` from the amplifier to the drivers,
  `amplifier` (from 1) and the coils' `wire` (mm). Without ways all drivers hang
  side by side on one amplifier. A filter has a `kind`, `parts` (values in place
  of those its kind gives, Ω, mH and µF), `held` (Fit to Target leaves it) and
  `off`.
- `losses`: `absorption`, `leak` and `port`, Q values at the box's own
  resonance, 0 for none; the defaults are usual starting values.
- `voltage` (2.83 V), `distance` (1000 mm), `in_wall` (Box Response in a large
  wall, true), `temperature` (20 °C), `surroundings` of the radiation (`open`,
  `floor`, `wall`, `floor_and_wall`), `listening` (the way to the listener; left
  out: where the first driver looks that looks to a side, else the way out of
  the first such port; the radiation of a box whose drivers and ports all go up
  or down is refused without it).
- `air_and_walls`: `solve`, `walls_move`, `highest` (1000 Hz), `standing`
  (`feet`, `floor`, `free`), `up`.
- `radiation`: `solve`, `lowest`, `highest` (50 to 5000 Hz; at most 20 000),
  `per_octave`, `angle_step` (°), `distance` (mm), `method`.
- `fit`: the target of Fit to Target: `from`, `to`, `slope` (dB for each octave),
  `level`, `least_impedance`, and the values sold of `resistors`, `coils` and
  `capacitors` (`e12`, `e24`, `exact`).

**The box.** `loudspeaker_box` gives everything that needs no solve:

```json
{"query": "loudspeaker_box", "study": "Loudspeaker1"}
→ {"found": true, "problem": null,
   "drivers": [{"name": "Woofer:1", "kind": "driver", "front": "outside", "rear": {"chamber": 0}, …},
               {"name": "Tweeter:1", "kind": "driver", "front": "outside", "rear": "closed", …}],
   "air": {"chambers": [{"volume": 12400000, "damping": [[0, 310000]], "point": [0, 0, 150]}],
           "ports": [{"from": {"chamber": 0}, "to": "outside", "length": 120, "area": 1963, …}],
           "sealed": [], "notes": []},
   "response": {"box_type": "vented", "frequencies": […], "level": […], "phase": […],
                "group_delay": […], "impedance": [{"size": […], "phase": […], "lowest": 5.9, "lowest_at": 180}],
                "drivers": [{"name": "Woofer:1", "excursion": […], "xmax": 5, …}],
                "ports": [{"name": "Port 1", "speed": […]}], "loudest": […],
                "tunings": [{"frequency": 41.8, "by": "Port 1"}], "lower_limit": 44.2,
                "chambers": [{"volume": 12.4, "filled": 0.03, "resonance": null}],
                "warnings": […], "notes": […]},
   "suggested": [{"driver": "Woofer:1", "boxes": [{"kind": "closed_butterworth", "volume": 9.1, …}]}]}
```

The air is found by itself: the closed regions between the bodies with the
ports closed. A driver, its magnet too, a brace and a port's own air are not in
a chamber's volume. A box that leaks is refused: `found` is false and `problem`
has the reason in words (`text`), the place (`at`, mm) and how wide the opening
is there (`width`). With `loudspeaker` the answer is of these values in place of the
study's, before a command keeps them; `values` are the ones it is of, whole. A
slit under 1 mm around a driver's frame counts as sealed
and is told in `sealed` and `notes`. In `air` volumes are in mm³; in `response`
in liters, excursions in mm (peak), port speeds in m/s (peak) and levels in dB
at the study's voltage and distance. `loudest` is the largest level by the
drivers' largest excursion and rated power.

**Tuning.** `tune_loudspeaker` looks for the port's length that gives the box a
resonance at `frequency` and puts it into the parameter the study names for the
port, in one undo step: it rebuilds a copy of the design with each length, so
that whatever follows the parameter counts. Other ports with the same parameter
get the length too: the box is tuned by all of them. Ports between the same two
spaces have one resonance together, and `tunings` gives it the name of one.

```json
{"cmd": "tune_loudspeaker", "name": "Loudspeaker1", "port": "Port 1", "frequency": 42}
→ {"port": "Port 1", "parameter": "PortLength", "before": 100, "value": 118.4, "text": "118.4 mm", "frequency": 42.0}
```

**Solving.** `loudspeaker_estimate` tells what the sound around the box takes:
`seconds`, `memory`, `device`, and by frequency the elements and whether it is
solved `direct` or `iterative`. `solve_simulation_study` solves the air and the
walls, then the radiation. Its progress has `loudspeaker`: the `part` solved
now, the `frequency`, `solved` of `wanted` and `seconds_left`. A solve that is
stopped during the radiation ends with what it has (`stopped` true), and the
next one goes on from there; a wider range or more frequencies keep the solved
ones too. `solve_simulation_study` with `stop_after` (seconds; `mitcad-cli
simulate --stop-after`) stops by itself at the first frequency solved after
that long, so that a long radiation can be solved in parts; any other study
refuses it. A change of a filter, the voltage or a loss of a port never needs a
new solve of the radiation: every cone and port is solved by itself and the
crossover is applied when the results are asked for.

`simulation_results` gives `box` (as `response` above), `parts` (the crossover's
resistors, coils and capacitors, each `of` its way), `inside` and `outside`,
null while they are not solved for the design as it is (`out_of_date` true when
they were for an earlier one), `complete`, `units` and `limits`:

- `inside`: `frequencies`, `level`, `phase`, `box_level` (Box Response there),
  `ways`, `impedance`, `standing_waves` (`frequency`; `meets` and `driver`, how
  strongly the cone does that meets it the most, 0 to 1; `port_meets` and `port`,
  the same of the ports to the outside, null without one), `air_resonances`
  (with the ports open: `frequency`, the `port` with the largest part in it, and
  `tuning`, whether the ports' air swings against the chambers'; a port between two
  chambers has its tuning here and not among the standing waves),
  `wall_modes` (with the panel each moves), `panels` (each one's speed, mm/s; with
  several `ways` the sum of theirs, which is the most it can be), `liveliest` (the
  panel that moves the most and where).
- `outside`: `level`, `phase`, `power` (dB over 1 pW), `directivity_index`,
  `angles` with `horizontal` and `vertical` (dB by frequency and angle; null
  behind a wall), `coverage` (the angles to the left, right, down and up within
  6 dB), `edges` (what the box's edges do to each driver), `panels` and `walls`
  (their sound beside the drivers', dB), `solved` of `wanted`,
  `pictures_up_to` (Hz).

`simulation_report` has the drivers' data, the materials, the settings and these
results at every octave, and says which of `inside` and `outside` is turned off or
not solved for the design as it is now. Like the pictures it takes the session's
solves.

**Pictures.** `loudspeaker_picture` with `show` and a `frequency` (the nearest
solved one is taken): `air` (the pressure in a `section`), `air_at_walls`,
`walls` (their movement), `around` (a plane through the box and `reach` mm
beyond), `on_the_box`; `chambers` needs no frequency and takes `loudspeaker` as
`loudspeaker_box` does. The answer has `points`
and `triangles` flat, and at each point the phasor `real` and `imaginary` (Pa;
of `walls` three each, mm). What is seen at a phase φ is
real·cos φ − imaginary·sin φ.

**The crossover.** `loudspeaker_crossover` gives the ways, their passive `parts`
(way, filter, part, kind, value, unit, a coil's resistance), the curves of each
way (`way_curves`) and of the whole, what each amplifier sees, and the `target`
with its `largest_difference`, by `basis`: `box` or the solved `radiation`. With
`ways` the answer is of these in place of the study's, before a command keeps
them (of the radiation with the same drivers on each way).
`fit_loudspeaker` fits the filters' values to the target and rounds the parts to
values that are sold; `list_loudspeaker_parts` puts the parts among the design's
purchased items; `save_loudspeaker_response` writes `.frd` and `.zma` files and
the active filters as text, of the radiation also at the angles in `horizontal`
and `vertical`, those too for the listener's `distance`. The first line of a file
says of what, with what voltage and how far away it is. The study's solves are those
of the session: after a design is opened ask `simulation_results` with its `cache`
first, also for `loudspeaker_picture`, `fit_loudspeaker` and a crossover by
`radiation`. Two names that would give the same file get a number (`-2`). It
writes over files of the same names; the answer has all `files` and those that
were `existing`, and with `dry_run` nothing is written. A
`resonance_correction` has the resistance of its coil's wire taken off its
resistor, unless its `parts` are given. The parameters a study lists, its kept results and a
parameter's range work as for the flow studies ([Simulation: parameters and
kept results](#simulation-parameters-and-kept-results)); a range works out Box
Response only.

The walls' vibration has not been compared with measurements, wood counts alike
in every direction, a cone counts as rigid up to the frequency
`rigid_until`, and the losses are starting values: `limits` says so in every
answer.

Code: `core/acoustics` (the calculations), `core/model/src/simulation/loudspeaker*.rs`
and `crossover.rs`, `core/model/src/document/simulation_loudspeaker*.rs`,
`core/model-api/src/simulation_loudspeaker.rs`. Tests: `core.acoustics`, the
modules' own in `core.model`, `cli.simulation_loudspeaker`,
`cli.simulation_loudspeaker_walls`, `cli.simulation_loudspeaker_radiation`,
`cli.simulation_loudspeaker_crossover`, and `cli.simulation_loudspeaker_long`
(the published measurements).

<!-- /unfinished -->

## Simulation: wind turbine performance

A study of the kind `wind_turbine` gives what a modelled open rotor takes from
a steady wind along its axis: shaft power, torque and thrust at a wind and a
rotation speed, its best rotation speed and the torque it starts with. MitCad
finds the blades on the study's bodies as in a
[propeller study](#simulation-propeller-performance), and the side the wind
comes from: the one from which it gives the rotor more power with its leading
edges ahead. The bend of a plate as thick all along does not tell its leading
edge here: it is the round edge where the other one is cut off square, and
`notes` ask to check the direction then, and when both edges are alike.

```json
{"cmd": "add_simulation_study", "kind": "wind_turbine", "bodies": ["Rotor"],
 "wind_turbine": {"wind_speed": 8, "rotation_speed": 450}}
```

`wind_turbine` is the operating point and what may be set right about the
rotor found; the whole object replaces the study's in `edit_simulation_study`.
A study of another kind refuses it.

| Field | Meaning | When left out |
|---|---|---|
| `wind_speed` | m/s, up to 100 | 0: not set; Check says that there is no wind |
| `rotation_speed` | rpm, up to 200,000 | 0: not set; Check says so |
| `wind_from_other_side` | the wind comes from the other side than the one found | false |
| `height`, `temperature`, `axis`, `reverse`, `blade_start` | as in a propeller study | as there |

`simulation_blade` answers as for a propeller study, with these differences:

- `wind_direction`, where the wind blows to, in place of `thrust_direction`;
- `rotation` is seen from behind the rotor, looking into the wind;
- `twist` is positive with the leading edge turned into the wind; `camber`,
  `zero_lift` and the y of `outline` are positive down the wind, the side to
  which a wind turbine's blade bulges. `notes` say when it bulges the wrong way;
- with `wind_turbine` in the query it tells the blades and the wind's side for
  those values in place of the study's own, which stay as they are:
  `{"query": "simulation_blade", "study": "WindTurbine1", "wind_turbine": {"wind_from_other_side": true}}`.

Refused in words: no wind, no separate blades around the axis, a ring that
closes their tips, blade tips faster than 0.7 times the speed of sound.

`simulation_results` gives:

- `power` (W, at the rotor's shaft; negative: it has to be driven), `torque`
  (N·m), `thrust` (N, down the wind), `power_coefficient` = P/(½ ρ V³ A),
  `thrust_coefficient` = T/(½ ρ V² A), `tip_speed_ratio` = Ω R/V, `stalled`
  (the share of the blades' length), `tip_mach` and `reynolds`;
- `starting_torque`: of the rotor standing still in this wind (N·m); negative:
  the wind turns it the wrong way;
- `best`: the rotation speed with the most power in this wind, a row as below;
  null when the rotor gives no power. `runaway_speed` (rpm): what it reaches
  when nothing holds it; null when the blade tips reach the method's limit
  first;
- `over_tip_speed_ratio` (this wind, from standing still on; `best` is a row of
  it), `over_wind` (this rotation speed) and `over_wind_at_best` (each wind's
  best rotation speed): rows of `wind_speed`, `rotation_speed`,
  `tip_speed_ratio`, `power`, `torque`, `thrust`, `power_coefficient` and
  `thrust_coefficient`;
- `stations`: rings of a blade with `from`, `to` and `radius` (mm),
  `power_per_length` (W/m of one blade), `thrust_per_length` and
  `drive_per_length` (N/m, down the wind and with the rotation),
  `angle_of_attack`, `reynolds` and `stalled`;
- `wind_speed`, `rotation_speed`, `air`, `blades`, `diameter`, `blade_start`,
  `rotation`, `axis`, `wind_direction`, `notes`, `warnings` and `limits`.

`simulation_field` colors the bodies by `power_per_length` (the default) or
`angle_of_attack`. `simulation_studies` gives a solved study's
`wind_turbine_results` (`power`, `torque`, `thrust`, `current`). The results
folder keeps them in `<key>.wind-turbine.json`.

The method is the propeller study's blade element momentum theory, with Buhl's
relation where the rotor is loaded beyond it. What it was held against is in
`core/propeller/README.md`, and `limits` say how far off it was: near the best
speed of a measured rotor of 0.8 m the power came out 9 to 18 % too low; where
the blades stall up to 65 % too high. Left out: generator, gearbox and bearing
losses, a tower, gusts, wind from the side, ducts, vertical axes and water.

## Simulation: fan performance

A study of the kind `fan` gives the pressure a modelled fan makes over its flow
at a rotation speed, with its shaft power and efficiency, and the thrust with
which a rotor in a duct stands. It takes axial rotors in a duct or a frame,
ducted fans and blowers, made by [Fan](solid-features.md#fan-axial-ducted-and-blower)
or in any other way. Add the rotor and its housing: a blower's lid too.

```json
{"cmd": "add_simulation_study", "kind": "fan", "bodies": ["Rotor", "Frame"],
 "fan": {"rotation_speed": 2000}}
```

MitCad finds which body turns: the smallest one with blades. The rotor has to be
one body. Round an axial rotor it reads the duct beside the tips, its gap, a
ring at the tips, how round the inlet is, the free area of the outlet and the
vanes or struts; round a blower's wheel the spiral, its tongue, its smallest
section and its outlet. The spiral tells which way the wheel turns, also when
its blades lean forward.

`fan` is the operating point and what may be set right about the fan found; the
whole object replaces the study's in `edit_simulation_study`. A study of another
kind refuses it.

| Field | Meaning | When left out |
|---|---|---|
| `rotation_speed` | rpm, up to 200,000 | 0: not set; Check says so |
| `gap` | between the rotor and what it runs in (mm): round an axial rotor's tips, or at the inlet of a blower's wheel | read off the housing |
| `axis` | `{"origin", "direction"}` the rotor turns about, in the design's coordinates | found |
| `reverse` | it turns the other way than found | false |
| `height`, `temperature` | the height above the sea (m) and the air's temperature there (°C) | 0 and 15 |

An axial rotor needs its duct: a study without the housing's body is refused in
words until `gap` is given, and then a plain duct with a rounded inlet is taken.
A wheel without a housing blows into free air.

`simulation_fan` tells the fan found before any solve, as `fan`; with `fan` in
the query it tells it for those values in place of the study's own:
`{"query": "simulation_fan", "study": "Fan1", "fan": {"gap": 0.5}}`.

- `fan_type` (`axial` or `radial`), `axis`, `blades` (splitters included),
  `diameter` (a ring at the tips included), `inner_diameter` (where the blades
  begin), `gap` (mm), `rotation` (`clockwise` or `counterclockwise`, seen from
  behind, looking to where the air comes from), `air_direction` (the way the air
  enters), `entry` (the point of the axis where it does, before the rotor and its
  housing) and `notes`, what to check, in words;
- `axial`, null for a blower: `stations` (by `radius`, mm: the `chord`, mm, and
  the blade's `angle` to the plane of rotation, degrees), `ring_width`,
  `duct_diameter`, `outlet_area` (mm²), `vanes` (`count`, `behind` the rotor or in
  front of it) and `duct_modelled`;
- `radial`, null for an axial fan: `inlet` and `outlet` of the blades (`diameter`,
  `width`, `thickness`, mm, and `angle`, degrees from the circle about the shaft:
  over 90 curved forward), `shroud` (`closed` or `open`), `splitters_from` (the
  diameter at which every second blade begins) and `spiral` (`tongue_gap`,
  `throat_area`, `outlet_area`, `width`, `outlet_direction`; null without one).

Refused in words: no rotation speed, no fan found (with the reason for each
kind), a rotor or a wheel that touches its housing, a housing round a wheel that
is no spiral or has no lid, blade tips faster than 0.7 times the speed of sound.

`simulation_results` gives:

- `curve`: 25 rows by rising flow, from a tenth of the largest to the one at which
  the pressure ends: `flow` (m³/h), `pressure` (Pa, static, at the outlet over the
  air's own), `total_pressure` (with the energy of the speed through the outlet),
  `shaft_power` (W), `torque` (N·m) and `efficiency` (%, by the static pressure);
- `best`: the row with the highest efficiency; `free_flow` and
  `highest_pressure`: the curve's ends;
- `standing`, null for a blower: the fan blowing into free air with nothing before
  it: `thrust` (N), `flow`, `speed` (of the jet, m/s), `shaft_power`, `torque` and
  `figure_of_merit`;
- `cooling_curve`: rows of flow and pressure as a cooling study's fan takes them
  (below);
- `fan` as above, `rotation_speed`, `air`, `tip_mach`, `units`, `warnings` and
  `limits`.

There is no `simulation_field`. `simulation_studies` gives a solved study's
`fan_results` (`flow`, `pressure`, `shaft_power`, `efficiency`, `free_flow`,
`thrust`, `current`). The results folder keeps them in `<key>.fan.json`.

**In a cooling study** a fan names a fan study in place of its `curve`:

```json
{"cmd": "edit_simulation_study", "name": "Cooling1", "cooling": {
  "heat": [{"body": "Chip", "power": 5}],
  "fans": [{"name": "Fan", "face": "F1:side1", "study": "Fan1"}]}}
```

The cooling's solve takes the curve the fan study has with the design as it is,
and solves the fan study first when it has no current results; a change of the fan
puts the cooling out of date. A cooling study's curve must not rise with the flow:
below the flow with the fan's highest pressure, where the blades stall, that
pressure stands. A fan study deleted or renamed later is told by Check.

An axial rotor goes by the propeller study's blade elements in a duct that holds
the flow, a blower by the pump study's balance of losses with air as the liquid.
What both were held against is in `core/propeller/README.md`, "In a duct", and
`core/pump/README.md`, "A fan's wheel in air", and `limits` say how far off they
were for each kind. Left out: noise, grilles and filters, what stands before the
inlet, a blower's second inlet, several rotors behind each other and the motor's
losses.

### Implementation of the fan study

The study is in `core/model/src/simulation/fan.rs`, its part of the document in
`core/model/src/document/simulation_fan.rs` (reading, solve and results by
`RotorStudy`, as a propeller study's), its answers in
`core/model-api/src/simulation_fan.rs`. Tests: `core.fan` (the methods against
measured fans), `cli.fan_study_geometry` (generated fans read back, and a curve
in a cooling study).

## Simulation: curves around a section and along a path

Two curves of a solved study's results. Both answer
`{"study", "solved": false}` while the study has no results.

`simulation_section_curve` `{study, section, moment}` gives the pressure
coefficient around each body that a plane cuts, of an external flow study.
`section` is the plane as `simulation_field` takes it (`normal` with `share` or
`origin`), `moment` is `mean` (the default) or `last`.

```json
{"query": "simulation_section_curve", "study": "ExternalFlow1", "section": {"normal": [0, 1, 0], "share": 0.5}}
```

- `bodies`: one for each cut body, with its `name`, its two `sides`, and its
  `lowest` and `highest` value (`{pressure_coefficient, place, point}`; null
  where the body has no value). No bodies: the plane misses them all.
- A side has `side`, `place` (0 at the body's front, 1 at its end along the
  flow), `pressure_coefficient` and `points` (three numbers each, mm), all in one
  order. `side` is `upper` or `lower`; where the plane lies flat, so that neither
  is above the other, it is the way the side faces: `+x`, `-x`, `+y`, `-y`.
- A coefficient is null where the cells do not see the flow (a gap thinner than
  they are) and between two pieces of one body: the curve breaks there.
- Only the outer outline counts, not the inside of a hollow body.
- `along_flow` is false, and `bodies` is empty, for a plane that stands square to
  the flow: a body's front and end are not in it.
- `origin` and `normal` are the plane's, `current` says whether the results are
  of the study as it is, `checked` and `warning` what the numbers are worth, as
  in `simulation_results`.

`simulation_path_curve` `{study, path, quantity, load_case, time, reach, scale,
so_far, moment, averaging}` gives a result over the distance along a path.

```json
{"query": "simulation_path_curve", "study": "Static1", "path": [{"body": "F1.b0", "edge": "E{F1:side0|F1:top}"}], "quantity": "stress_xx", "load_case": "Service"}
```

- `path`: edges (`{"body", "edge"}`) and sketch curves (`{"sketch", "curve"}`),
  each with the `occurrence` that places it, in any order. They meet end to end;
  the path starts with the first of them when that is at an end of it. Curves
  that branch, do not meet, or are closed beside others are refused in words.
- `quantity`, `load_case` (also a mode or a load step), `time`, `reach` and
  `so_far` are what `simulation_field` takes for the study; of an external flow
  `quantity` is `pressure` (the default) or `air_speed`, with `moment` `mean` (the
  default) or `last`, and a load case is refused.
- The answer: `distance` (mm from the path's start), `points` (three numbers
  each, mm) and `values` in `unit`, all in one order; `length`, `closed`, `min`
  and `max`, `quantity`, `load_case`, `current` and `warning`; of a study over
  time the `time` read and its `end` (s).
- `points` and `distance` are of the bodies at rest. `drawn` has the same places
  on the shape as `simulation_field` draws it at this `scale` (its own when left
  out); null for an external flow.

**Studies with results in their bodies** (static, nonlinear, thermal, thermal
stress, modal, buckling, topology, print strength, drop): each value is the one a
probe of `simulation_field` has at that place, with its sign. An edge reads the
body it was picked on, also where another one touches it; a sketch curve reads
whichever body it runs through. Null outside the bodies, where a body has no such
value (a safety factor without a yield strength), and everywhere for
`contact_pressure`, `contact_gap`, `contact_sliding` and a member's diagram, which
are not values inside a body.

**External flow studies**: on an edge of the study's bodies the values are those
of the body's colors there, through the open flow the flow's own, as a probe
reads them. Null inside a body, outside the solved space, and on a surface that
the cells do not see, though the colors are filled in from beside it there.

A study of another kind is refused. To read one, give its values at the path's
places in `curve_json` (`core/model-api/src/simulation_path.rs`).

## Simulation: aircraft loads

A strength study can carry what the air does to a wing, a tailplane or a fin. The
load names an `aerodynamics` study; nothing is transferred.

```json
{"cmd": "add_simulation_study", "name": "Spar", "bodies": ["Spar"],
 "supports": [{"name": "Root", "faces": ["F18:bottom"], "type": "fixed"}],
 "loads": [{"name": "Level", "type": "aircraft", "study": "Aircraft1"},
           {"name": "Pull-up", "type": "aircraft", "study": "Aircraft1", "speed": 18, "angle": 8}],
 "load_cases": [{"name": "Level", "loads": [["Level", 1]]}, {"name": "Pull-up", "loads": [["Pull-up", 1]]}]}
```

- **The flight** is the one the aircraft study was solved in. `speed` (m/s) and
  `angle` (the angle of attack, degrees) take the place of the solved flight's,
  each by itself. A flight outside the range the method holds for is refused as
  `simulation_air_forces` refuses it.
- **It follows the aircraft study.** That study is calculated first when it is
  not current, and its key is a part of this study's: a change of it puts the
  results out of date. A rename is followed; a study that is gone is told by
  `simulation_check` (`load Level: there is no aircraft study Aircraft1`).
- **The bodies** are those both studies have, in the same place, that belong to a
  surface of the aircraft or to a control surface on it; of a linked wing, the
  parts of the Wing or the Wing Structure. Each surface's strips act on its
  bodies in this study, whichever they are: a spar alone carries the whole load
  of its wing. A surface with none of its bodies here gives no load, and a load
  without any such body is refused by the check.
- **Which half**: with `mirror` only the modeled half's strips act. Without it
  both halves' strips act where the surface's bodies reach to both sides; bodies
  that reach less than half as far to one side as to the other carry only the
  side they are on.
- **Each strip's whole force and moment** act near the strip's place on the
  bodies, and their sums are kept on any mesh. In the strips of
  `simulation_results` and `simulation_air_forces` they are `force` (N, at the
  strip's `at`) and `turning` (N·m), both in the design's axes.
- It takes no faces, no coordinate system, and no beams or shells. A topology
  study does not take it.

`simulation_results` of the strength study has `air_loads`, one for each load:
`load`, `speed`, `angle`, the whole aircraft's `lift` and `drag` (N),
`lift_coefficient`, `drag_coefficient`, `load_factor` (null without a mass), the
`surfaces` whose strips act, the `force` (N) and its `moment` about the design's
origin (N·mm) that act on the study's bodies, and the aircraft study's `warnings`
about this flight and these surfaces. They stand among the results' `warnings`
too, with the load's name before them. The study's notes say what is left out:
the fuselage's own air load, and that the lift stays the same while the wing
bends. Weight is a load of its own (`gravity`).

**A static study's parameters, kept results and range** go by the commands of
"Simulation: parameters and kept results". Besides the listed parameters,
`solve_simulation_range` takes `<load>.angle` (degrees) and `<load>.speed` (m/s)
of an Aircraft Load, which are not listed:

```json
{"cmd": "solve_simulation_range", "name": "Spar", "parameters": [
  {"parameter": "Pull-up.angle", "first": 0, "last": 10, "steps": 5},
  {"parameter": "SparDiameter", "first": "8 mm", "last": "12 mm", "steps": 3}]}
```

- The load has the row's own flight in place of the solved one; the design and
  the study stay as they are. `use_simulation_values` puts the step's parameters
  into the design and its flight into the load, in one undo step.
- The numbers: for each load case `<load case>.max_displacement` (mm),
  `<load case>.max_von_mises` (MPa) and `<load case>.min_safety_factor`; `mass`
  (kg); for each Aircraft Load `<load>.lift`, `<load>.drag` (N),
  `<load>.lift_coefficient`, `<load>.drag_coefficient` and `<load>.load_factor`.
  There are no curves.
- A step that differs from the one before only by its loads is solved on the same
  mesh.
- `mitcad-cli simulate wing.mitcad Spar --range "Pull-up.angle=0:10:5"`.

The load is in `core/model/src/simulation/aircraft_load.rs`, its part of the
document in `core/model/src/document/simulation_aircraft_load.rs`, the numbers in
`core/model/src/simulation/static_numbers.rs`. Tests: `core.model`
(`simulation::aerodynamics_tests`, `simulation::kept_tests`),
`core.model.analysis` (`simulation_range_tests`), `cli.simulation_aircraft_load`.

## Simulation: averaged, unaveraged and one element's nodes

A solve keeps each element's own stress and strain at its ten nodes. Several
elements meet at a node, and there they disagree by as much as the mesh is too
coarse for the stress. `simulation_field` and `simulation_path_curve` take
`averaging`:

- `averaged` (the default): at each node the mean of the tensors of the body's
  elements there, from which the shown quantity is worked out.
- `unaveraged`: each element's own. In `points` an element has a vertex of its
  own at each of its nodes, so that `values` may jump from one triangle to the
  next. `min`, `max`, `min_at`, `max_at`, `hidden`, `probes`, `iso` and the
  `section`'s cut face are of the same values. `hidden` also tells of a value that
  only an element inside has at a node of the outside. A probe reads the element
  it lies in.

Both are read from the same results: nothing is solved and the results' key
stays. The answer's `averaging` says which it is; it is null for a quantity with
one value at each node. A displacement is one of those and is given as it is.
Other such quantities (safety factors, contact results, infill, temperatures, a
member's diagram) and the studies without solid elements' stresses, a drop
study among them, refuse `unaveraged`: `Static1 has nothing unaveraged of this
quantity: …`. Beams and shells keep one value at each point of their surface and
have it either way.

With `"elements": true` the answer of a structural study also has `elements`,
for each triangle the number of the element it is of, and `results`, the key of
the results it was made from (`beside` has its own `results`). A triangle of a
beam's or a shell's surface has a number from -1 down. Both are left out for
temperatures, a member's diagram and a drop study's bodies after something broke.

**`simulation_element`** `{study, element, results, load_case, quantity,
averaging, scale, time, so_far}` reads the nodes of one of these elements:

```json
{"query": "simulation_element", "study": "Static1", "element": 12, "quantity": "stress_xx", "load_case": "Service", "averaging": "unaveraged"}
```

- `at` has each node's place and `drawn` where the picture at this `scale` has it,
  three numbers each (mm).
- `von_mises` (MPa), `equivalent_strain` and `displacement` (mm) have one number
  for each node, and `values` the shown `quantity`'s in `unit`. They do not depend
  on `scale`. With `unaveraged` the stresses and strains are this element's.
- A beam's or a shell's triangle has its three corners, and `equivalent_strain` is
  null: their strains are not kept.
- `results` is the field's: when the study has other results by now, the query is
  refused, since the numbers may name other elements.

Code: `core/fea/src/surface.rs` (`Averaging`, `Values`, `values_of`, `node_field`,
`SurfaceField::owners`), `core/fea/src/cut.rs`, `core/fea/src/iso.rs`,
`core/fea/src/probe.rs` (`read_at`, `values_at_nodes`),
`core/model-api/src/simulation_element.rs`. Tests:
`a_probe_reads_the_averages_the_colors_show` (two elements of 100 and 200 MPa)
and `simulation_averaging_8205_tests` (a solved bar).
