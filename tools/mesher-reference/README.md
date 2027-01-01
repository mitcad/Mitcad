<!-- SPDX-License-Identifier: MIT -->
# The analysis mesher's reference meshes

mitcad#1335 section 16 (criterion 2 of section 15), mitcad#3881: MitCad's
analysis mesher (`core/tetmesh`, FieldCraft's volume mesher on the
kernel's surface) is compared with a second one, the reference mesher, on the
same bodies at the same element size. The reference mesher is used **only as a
development tool** that produces reference data: it is never linked into
MitCad and never packaged (LGPL-2.1; mitcad#1335 section 3). Its Python
package is run as a program.

## The data

`netgen-reference.py` meshes each body of a list with the reference mesher once (and
again on request) and writes, per body, the statistics MitCad's mesher
reports for its own meshes: the element and node counts, the faces of the
body and how many of them the mesh covers, the mesh's volume and the
body's, the smallest and largest dihedral angle, the radius ratio's lowest
and mean value and its distribution in ten bins. It writes the folder that
goes into the private test files: the STEP files, one JSON per body, with
`--cli` its finite element results, and `index.json` listing them with every
file's SHA-256. The meshes it also writes, `<name>.mesh.json`, are left out of
the stored set ("What is stored", below).

    python3 -m venv build/netgen-venv
    build/netgen-venv/bin/pip install netgen-mesher
    build/netgen-venv/bin/python -I tools/mesher-reference/netgen-reference.py <list.tsv> <out folder>

The list has a line per body, separated by tabs: a name, the STEP file
(relative to the list) and the element size in mm, and optionally the
body's name in a STEP with several (needed there: the run stops on a STEP
with several solids and no name, or on a name that is not exactly one
solid's, as MitCad's `simulation_mesh_body` query meshes one body). The bodies (section 16): the reference mesher's two
STEP tutorials (`frame.step`, `screw.step`) as a smoke test and about fifty
bodies of the design corpora chosen for variety (thin walls, fillets,
threads, small faces, assemblies), exported as STEP. The corpus bodies are
the owner's designs: they stay in the private test files.

The out folder is stored as `analysis/mesher-reference/` of the private
test files; its `index.json`'s SHA-256 (printed at the end of the run) and
the folder's path are written in mitcad#1335's section 16.

### The stored set (mitcad#4811)

Generated on 16.12.2026 with version 6.2.2608 of the reference mesher (the package
that the commands above install, in a virtual environment of its own) on the simulation branch
after FieldCraft's 11.12.2026 build (mitcad#4667). 52 bodies, each
meshed at a twentieth of its bounding box diagonal rounded to two
significant digits (the analysis mesher's own default size, so the
reference speaks of the meshes a user gets without setting a size):

- the reference mesher's two STEP tutorials (smoke test);
- public machined test parts;
- parts of a supplier's CAD library: thin walls, small faces, many faces,
  plain parts and single bodies of assemblies;
- synthetic feature models, bodies of the owner's designs, kernel test
  shapes and the geometry cases of the private test files.

Every stored STEP holds exactly one solid, so the comparison needs no body
names: a body of an assembly, or of a file with loose sheets, is written
alone into a STEP of its own by the reference mesher's OCC writer, and the files are
named `<group>-<first 8 hex digits of the source's SHA-256>.step`. A
candidate was left out when the reference mesher could not mesh it (an error or a
crash in it), took more than five minutes, or made more than 200 000
elements (long thin-walled extrusions, whose walls drive the mesh to
millions of elements at that size). The folder also holds `list.tsv`, the
list the run took (run it again with the command above), and
`sources.tsv`, each body's source file (private); its journal `README.md`
lists the candidates left out and why.

## The comparison

`MITCAD_MESHER_REFERENCE` points at that folder. The ctest
`cli.mesher_reference` (`tools/cli/mesher-reference-test.cmake`) imports
each body's STEP file (checking its SHA-256 first), meshes it with
MitCad's analysis mesher at the reference's element size (the
`simulation_mesh_body` query) and holds it to the reference
(`core/model/src/simulation/reference.rs`):

- the body has the faces the reference read, and every face is meshed
  where the reference meshed every face (no tolerance);
- the worst element is no worse: its radius ratio and smallest dihedral
  angle no lower, its largest dihedral angle no higher;
- the distribution is no worse: no larger share of elements with a radius
  ratio under 0.3 and no lower mean radius ratio;
- the mesh's volume is no farther from the body's than the reference's.

The element counts and node places are not targets: two good meshers never
make the same mesh. Without the folder the test is skipped.

The ctest compares only the bodies named in `check-cases.txt` (how they were
chosen: "The ctest's bodies with results", below), each allowed 90 s, so that
it stays well inside a check (the whole set of 52
took over an hour in a check build, mitcad#4811). It meshes four of them at a
time ("The ctest's time", below). The bodies of
`known-worse.txt`, each with the ticket that follows it up, are compared
and their failures listed, but they do not fail the test; one that has
become no worse is named in the output to be taken off the list. In the
full-set run (120 s per body) 25 bodies meshed, 2 of them no worse than the
reference and 23 worse (mitcad#5558: a lower mean radius ratio on most,
slivers on some, 2 to 17 times the elements), and 27 did not mesh: 8 were
refused by the element limit and 19 took longer than 120 s (mitcad#5585).
The whole set is compared on request:

    tools/mesher-reference/compare-all.sh <mitcad-cli> <work folder> [seconds per body]

On Windows (the build VM, no bash needed) the same run is

    powershell -ExecutionPolicy Bypass -File tools\mesher-reference\compare-all.ps1 -Cli build\dev\mitcad-cli.exe -Work <work folder> [-Seconds 120] [-Reference C:/dev/mesher-reference]

which sets `MITCAD_MESHER_REFERENCE` from `-Reference` (forward slashes)
when given and runs the same CMake script.

Both print each body's line (elements, worst radius ratio, seconds, the
reference's, and the largest displacement when the results are compared)
and each place it is worse as soon as the body is meshed, and write
`results.tsv` in the work folder, one line per body. Each body's estimate, what
Mesh Settings would show before meshing, is listed at the end beside the
finished mesh's elements with the difference in percent, and is the last column
of `results.tsv` (mitcad#7092). The ctest fails for an estimate further off than
`estimates.txt` allows its body (mitcad#7232); `compare-all` judges none. The
finite element
results (below) count as places it is worse as well; the speed comparison
(criterion 3, below) is a separate run on request, not part of this test.

## The finite element results (mitcad#5180)

The rest of criterion 2: MitCad's solver on the reference mesh against MitCad's
solver on MitCad's mesh, so that the meshers alone are compared. The tool
keeps each body's mesh as `<name>.mesh.json` (its nodes, and its tets'
corners with the reference mesher's mid-edge nodes when it makes the mesh second order;
straight edges otherwise), and with `--cli <mitcad-cli>` solves the agreed
study on it with MitCad's solver and keeps the answer as
`<name>.results.json`:

    build/netgen-venv/bin/python -I tools/mesher-reference/netgen-reference.py --cli build/dev/tools/cli/mitcad-cli <list.tsv> <out folder>

The agreed study (`core/model/src/simulation/reference_results.rs`) needs
no faces named, so both meshes get the same one: a steel body (210 000 MPa,
Poisson's ratio 0.3) held on an elastic bed where it lies flat on its bounding
box's lowest side along X, Y or Z (the first of them with a flat face there; its
plane and the bed's stiffness are stored), under gravity along the next axis.
Displacements are measured from the held side's own motion. The reference's
values are of its mesh split into eight pieces an element, once or twice; why
both: "What the first comparison showed", below. The agreed points are up to
eight places inside the body, spread apart, at least an element size from
its surface and in the far three quarters from the support, so neither the
held side's edge nor a re-entrant corner of the body is among them.
Stored: the support's plane, the points with the displacement and von
Mises stress there, and the largest displacement.

`cli.mesher_reference` then meshes the body with MitCad's mesher as before,
solves the same study on its mesh and holds it to the stored results: the
largest displacement and each point's displacement within 1 % of the
reference's largest, each point's von Mises stress within 3 % of the
reference's there (a point whose stress is under a tenth of the points'
largest compared against that tenth). A body whose index entry has no
`results` (the folder written without `--cli`) gets the mesh statistics
alone and is named in a line of its own. A body without an agreed point (no
element far enough from the surface: a thin part) is held to the largest
displacement alone. The test says of how many bodies it asked displacements,
and of how many stresses.

When the study has changed and the meshes have not (mitcad#7358), `--again`
solves on them again. The reference mesher is not needed, any Python 3 runs it:

    python3 -I tools/mesher-reference/netgen-reference.py --again build/dev/tools/cli/mitcad-cli <out folder> [name ...]

The folder must still hold the `*.mesh.json` files. The results of every body, or
of those named, and `index.json` are written anew. A solve of a split mesh may
take 8 GiB and has up to 250 000 elements, a million degrees of freedom. Stored
results of the study before its elastic bed are not compared: the test names them
and counts their bodies as without results.

Writing the set again (mitcad#7318): into a new folder, since the tool copies
the STEP files beside its list into it, with the stored `list.tsv` as the list;
then `list.tsv`, `sources.tsv`, `tools/` and the journal go along, and the
`*.mesh.json` files and `work/` stay behind. MitCad solves
on the reference mesh alone and does not mesh the body for it. A body the study
cannot be solved on does not stop the run: `index.json` says why under
`no_results`, and the run lists those bodies at its end.

### What is stored (mitcad#7358)

`cli.mesher_reference` and `compare-all` read `index.json` and of each body
`<name>.step`, `<name>.json` and, where the index names it,
`<name>.results.json`. `diagnose.py` and `speed-compare.py` read no more than
these and `list.tsv`. The meshes, `<name>.mesh.json`, are read only by
`netgen-reference.py` as it solves on them, so they are left out of the stored
set (250 of the 259 MB of the set of 27.12.2026); `index.json` keeps their names
and SHA-256 and says so as `not_stored`.

### What the first comparison showed (mitcad#7358)

The set of 27.12.2026 was compared for the first time on 28.12.2026, and four
bodies were over the limits: netgen-screw, models-cc62c7c4, parts-1693fbda and
design-3a5cefe3. MitCad's meshes were not the cause on three of them, the study
and the reference's values were. It was found by solving the study on each
reference mesh with its elements split into eight pieces of the same shape
(a calculation apart from MitCad, which gives the stored values of the mesh as it
is to every digit printed):

- **The study.** The held side was fixed, and the edge of a fixed side is a place
  where the stress has no limit, as at a re-entrant corner, which criterion 2
  leaves out. 90 % of the screw's error lay in the 73 of its 991 elements that
  touch that side (95 % on a plain block, 68 % on parts-1693fbda), and two splits
  moved its largest displacement by 2.3 % and then 1.3 % more. On the elastic bed
  they move it by 1.6 % and 0.5 %, as a study without such a place does. A bed also
  lets the body move as a whole, which would make the 1 % easier to hold, so the
  displacements are measured from the held side's own motion.
- **The reference's values** carried the error of the reference mesh, as large as
  the limits. Against the same mesh split, on the bed:

| Body | Largest displacement | Stress at a point, the farthest | MitCad's stresses against the new values, the farthest |
|---|---|---|---|
| netgen-screw | -2.1 % | 2.0 % | 2.5 % |
| parts-1693fbda | -0.9 % | 3.6 % | 1.9 % |
| design-3a5cefe3 | -0.3 % | 3.8 % | 1.7 % |
| design-a023be08 | 0.0 % | 1.0 % | 1.9 % |
| design-0757d788 | 0.0 % | 0.4 % | 1.3 % |
| design-08b70d3a | 0.0 % | 0.8 % | 1.1 % |

The last column holds the stresses MitCad's meshes gave on 28.12.2026 to them,
corrected by what the bed changes on the reference mesh. The limits are as they
were, 1 % and 3 %, and MitCad's side is still its mesh as it is, with the stresses
a probe shows. Its displacements on the bed are not known before the next run.

**Which side was nearer the truth** was asked again without the reference meshes:
the release candidate 0.98.0-rc2 itself solved the first comparison's study, the
side still fixed, on finer meshes of its own. Against the finest of them the
largest displacement was:

| Body | Reference, stored (elements) | MitCad at the size (elements) | MitCad's finest (elements, share of the size) |
|---|---|---|---|
| netgen-screw | -3.7 % (991) | -1.4 % (2 640) | 3.581e-5 mm (60 789, 0.3) |
| parts-1693fbda | -1.4 % (3 308) | -0.4 % (6 220) | 1.650e-5 mm (55 488, 0.34) |
| design-3a5cefe3 | -0.4 % (4 841) | -0.2 % (7 311) | 5.785e-6 mm (67 591, 0.45) |
| models-cc62c7c4 | -6.7 % (1 801) | -3.6 % (4 787) | 1.066e-3 mm (58 172, 0.25) |

MitCad's mesh was the nearer one there and at each of the 24 agreed points'
displacements. The stresses of the split reference meshes agree with MitCad's
finest meshes within 0.3 % at the screw's points, 0.5 % at those of
parts-1693fbda and 1.0 % at those of design-3a5cefe3, where the stored ones were
up to 2.0 %, 3.5 % and 4.6 % off. So two meshers' meshes, made finer in two ways,
lead to the same values, and those are what the comparison now holds MitCad to.

### The body the size does not resolve (mitcad#7358)

models-cc62c7c4 is two frames of 2 mm walls, one on the other, joined along a
strip 1 mm wide, and both meshers mesh it at 3.9 mm. Held fixed, MitCad's largest
displacement is 3.8 % under that of the reference mesh split twice, and the
reference mesh as it is 6.9 % under. So MitCad's mesh is the nearer one, and still
over the 1 %. The error lies along the strip at both ends of the frames. The
size field makes elements smaller along short edges, and this strip's edges are
long; only the strip is narrow. It is in `known-worse.txt` for its results alone:
its mesh is held to the reference's like the others'.

### The bodies without results (mitcad#7358)

This is the set of 27.12.2026, before the splits. Four of its 28 bodies with results
have over 31 250 elements, too many to split even once (parts-679f1ca7,
parts-b4b42a8d, models-7c30bb48, parts-946084f3), so 24 are left to have results of
the study as it is now.

Of the 52 bodies written on 27.12.2026 with version 6.2.2608 of the reference
mesher, 28 have results. On
15 an element is refused as inverted or flat: every element's corners make a
sound tetrahedron, but the reference mesher puts the mid-edge nodes on the curved surface
without moving the inside along, and in at least one element of each mesh that
turns the element inside out at a corner. The two refused for a node that
belongs to no element (nist-737423af, nist-e081d518) have sound elements; their
STEP files also hold loose curves, most likely the source of the 1 418 and 1 189
nodes that no element uses. The other 7 need more than the 1 024 MiB the agreed
study's solve may take (373 146 to 750 375 degrees of freedom).

18 of the 28 have no agreed point, one has one and nine have eight.

### The ctest's bodies with results (mitcad#7358)

Each body's time in the ctest is its meshing, measured, and its solve,
estimated:

- meshing: its seconds in the bundle check of 27.12.2026, four at a time;
- degrees of freedom: three times the elements MitCad made in that check times
  the nodes per element of the reference mesh of the same body;
- the solve: 0.38 ms per degree of freedom, the median of the 19 reference
  meshes of over 25 000 degrees of freedom, from the time between writing a
  body's mesh and its results. That time holds the command line's start and the
  import too, and the machine did other work meanwhile: the rates spread from
  0.11 to 1.03 ms, the upper quartile is 0.54.

| Body | Degrees of freedom | Meshing | With the solve | Agreed points |
|---|---|---|---|---|
| design-a023be08 | 70 700 | 7 s | 34 s | 8 |
| design-0757d788 | 38 300 | 4 s | 18 s | 8 |
| design-3a5cefe3 | 36 600 | 4 s | 18 s | 8 |
| parts-1693fbda | 34 000 | 5 s | 18 s | 8 |
| design-08b70d3a | 21 300 | 1 s | 9 s | 8 |
| netgen-screw | 16 700 | 4 s | 10 s | 8 |
| parts-b317ee17 | 47 300 | 4 s | 22 s | 0 |
| models-cc62c7c4 | 30 800 | 5 s | 17 s | 0 |
| Left out: cases-cb955806 | 148 600 | 29 s | 85 s | 0 |
| Left out: models-48880139 | 119 500 | 15 s | 60 s | 0 |
| Left out: parts-a7edd299 | 39 000 | 4 s | 19 s | 0 |

Dealt out to four workers as the ctest does it, the eight take 50 s, 67 s at the
upper quartile's rate and 117 s if every solve were as slow as the slowest. All
eleven would take 104 s. parts-e57f3bb9 has no results and is off the list too.
Measured on 28.12.2026 with the results in place: 27 s and 30 s for the twelve
bodies of the list before, so the estimate was high. The reference's splits add
nothing to it: the test solves on MitCad's mesh alone.

## Speed (criterion 3)

The meshing time against the reference mesher's is a run on request only, on the
reference machine, never part of every check: `speed-compare.py` meshes
each body of the same list at the same size with the reference mesher and with MitCad's
mesher (the command line's `simulation_mesh_body`, its `seconds`), three
times each, the fastest counted, and prints each body's times and ratio and
the ratio of the totals against the 1.5 limit (exit status 1 when over):

    build/netgen-venv/bin/python -I tools/mesher-reference/speed-compare.py build/dev/tools/cli/mitcad-cli <list.tsv> [<work folder>]

The 10 s limit of a typical part's mesh and solve (100 000 to 300 000
degrees of freedom) and Cancel's 1 s are asserted by ignored tests of
`core/model/src/simulation/speed_tests.rs`, run on request in a release
build on the reference machine (the Windows build VM):

    cargo test -p mitcad-model --release simulation::speed_tests -- --ignored --nocapture

Each prints what it measured before it asserts, so a failing run still
says by how much.

## The mesher's diagnosis (mitcad#5585)

For the bodies that make far more elements than the reference or take
long, `diagnose.py` asks the command line's `simulation_mesh_body` with
`diagnose` for each body (all of `index.json`, or those named or listed
with `--cases`) at the reference's element size:

    python3 -I tools/mesher-reference/diagnose.py build/dev/tools/cli/mitcad-cli <work folder> [--seconds 120] [--size-only] [--cases FILE] [name ...]

Each answer is kept as `<name>.diagnosis.json` in the work folder; a line
per body (the element counts of the uniform field, the whole field and its
sources, the run's outcome, time and elements, the elements' sizes against
the field, the slowest stages and the faces adding the most elements) is
printed and written to `diagnosis.tsv`. What the answer holds:
`core/model-api/src/reference/simulation.md`, "Simulation: the mesher's diagnosis".
The line also gives the surface's points and needles as the kernel gave
them and as sized to the field before the volume (`core/tetmesh/README.md`,
"The surface sized to the field"), and when the sized surface's
tetrahedralisation was refused, why and on which face. Since mitcad#5558
it also gives where the tetrahedralisation added points on the surface's
edges (its Steiner points: how many, on edges inside a face or between
two, and the three faces with the most), the worst element's quality
stage by stage in the volume mesher's own measure (the tetrahedralisation,
the improvement passes, the mesh on the exact geometry, with the worst
radius ratio before and after) and the worst element of the mesh: its
radius ratio, dihedral angles, shortest over longest edge, size against
the field, and its faces and corners on the boundary with the body's faces
there.

## Why the meshes are worse than the reference (mitcad#5558)

What the runs so far show (the full-set run of mitcad#4811 and the
diagnosis runs of mitcad#5585 on the surface sized to the field), body by
body against the reference at the same `max_size`:

- **Where the size field is uniform, the count is the size's meaning.**
  On a plain block meshed at 1.7 mm (design-08b70d3a: no curvature, no
  local size, the field's count that of the largest size everywhere) the
  mesh follows its field: 5 467 of its 6 599 elements have a mean edge
  between 0.75 and 1.5 of the size. The volume mesher refines an element
  whose circumradius exceeds 0.95 of the size (FieldCraft's refinement:
  the regular element of edge 1.55 times the size), so its elements are of
  the size or smaller; the reference's 3 306 elements in the same volume
  are on average twice the volume (their regular edge about 1.16 times
  the size). This factor of about 2 is what `max_size` means to each
  mesher, not a fault of either.
- **On thin plates the mesh is several times finer than its own field.**
  A 3 mm plate at 8.2 mm (parts-b317ee17): its field asks for 4 349
  elements (the reference made 2 793), the mesh has 28 540, and 24 067 of
  them have a mean edge under 0.75 of the field's size, 5 566 under a
  quarter. The constrained Delaunay tetrahedralisation of its sized
  surface (6 166 points) added 7 415 points on the surface's edges, and the
  boundary triangles of its largest plane face are down to 0.05 of the
  size (FieldCraft's smallest gap between points): the excess is made
  before the refinement, on the boundary, where coarsening (9 064 edges
  collapsed) does not take it out. A 5 mm plate at 5.4 mm
  (parts-a7edd299) is the same: 7 319 such points on 4 639, 43 086
  elements for a field of 5 188. The new `steiner` part of the diagnosis
  says on which faces' edges those points lie, the next step to the
  cause.
- **The improvement runs to its cap.** On every body the last diagnosis
  run meshed (seven), the improvement stopped after its ten passes,
  inserting 141 to 5 138 points, and its passes are the slowest stages
  (up to 15 s each):
  the worst element stays below the schedule's target (dihedral angles
  between 30° and 150°), so every pass inserts again. The new `quality`
  part says the worst quality after each pass and after the boundary
  points are put on the exact geometry, and `worst_elements` where the
  worst elements lie (a flat element on two boundary faces of one curved
  face, a needle at a short edge, a sliver inside): which step leaves
  them, and so what to change.
- **The mean radius ratio** is lower on 20 of the 23 worse bodies of the
  full-set run (0.50 to 0.81 against the reference's 0.65 to 0.86): the
  smoothing leaves alone every element whose dihedral angles are all
  between 40° and 140° (FieldCraft's improvement threshold), where the
  reference's elements are more regular.

The diagnosis of the check's bodies and the three clearest sliver bodies
(cases-cb955806, models-7c30bb48, dataset-be474df8) is the next run:

    MITCAD_MESHER_REFERENCE=<reference folder> python3 -I tools/mesher-reference/diagnose.py build/dev/tools/cli/mitcad-cli <work folder> --seconds 120 --cases tools/mesher-reference/check-cases.txt models-7c30bb48 dataset-be474df8

### What changed (mitcad#5558)

The surface sized to the field is now remeshed isotropically on the exact
surfaces and the finished mesh's nodes are moved, and elements flipped,
for the radius ratio (`core/tetmesh/README.md`, "The surface remeshed and
the elements optimised"). On the check's bodies against the reference
(elements, worst radius ratio; before: the simulation branch with
mitcad#5585's sizing):

| Body | Before | After | Reference |
|---|---|---|---|
| design-08b70d3a | 6 599, 0.345 | 4 280, 0.500 | 3 306, 0.524 |
| design-0757d788 | 9 049, 0.316 | 7 373, 0.496 | 5 988, 0.451 |
| design-a023be08 | 14 379, 0.347 | 14 181, 0.489 | 5 806, 0.374 |
| design-3a5cefe3 | 42 007, 0.285 | 6 676, 0.520 | 4 841, 0.428 |
| models-48880139 | refused | 16 075, 0.191 | 6 224, 0.167 |
| models-cc62c7c4 | 5 853, 0.288 | 4 808, 0.399 | 1 801, 0.139 |
| cases-cb955806 | 56 577, 0.231 | 15 999, 0.396 | 9 046, 0.281 |
| parts-b317ee17 | 30 473, 0.332 | 5 495, 0.483 | 2 793, 0.183 |
| parts-e57f3bb9 | 19 398, 0.135 | 7 501, 0.267 | 3 507, 0.338 |
| parts-1693fbda | 39 704, 0.023 | 5 266, 0.319 | 3 308, 0.332 |
| parts-a7edd299 | 47 013, 0.322 | 6 845, 0.496 | 2 945, 0.319 |
| parts-d7b461b4 | 35 144, 0.001 | 7 474, 0.005 | 17 229, 0.003 |

Offline (`core/tetmesh/examples/mesh_surface.rs`): models-7c30bb48 was
refused, now 91 937 elements at 0.124 (reference 45 465 at 0.212);
dataset-be474df8 57 168 at 0.033, now 10 867 at 0.450 (4 550 at 0.230).
The constrained tetrahedralisation adds no points to a remeshed plate
(parts-b317ee17: 7 413 before), and the improvement's inserted points
fell accordingly.

Still worse, and why:

- **The mean radius ratio** is 1 to 2 % under the reference's on the
  blocks and plates (design-*, parts-a7edd299, parts-1693fbda). Node
  smoothing has converged there (more sweeps, steps or another objective
  change the third decimal) and the 2-3 and 3-2 flips found few
  improvements; the elements' connectivity, from Delaunay refinement,
  limits it. Edge removal (rings of four to seven, `optimize.rs`) is
  now made too; its effect is for the next run. Next: multi-face flips on the
  radius ratio, or smoothing inside FieldCraft before its tet10 step.
- **Worst elements at corners and curves** (parts-e57f3bb9: a corner of
  two planes and a cylinder; design-08b70d3a: a corner of a block): their
  corner nodes do not move, so their shape is the surface mesh's there.
  Boundary edge removal (`optimize.rs`) now turns the diagonals of plane
  faces there, two to seven elements round the edge; its effect is for the
  next run.
- **Thin walls** (parts-d7b461b4, and offline parts-4dfde390,
  parts-6a3ec106): a wall thinner than the size has flat elements across
  it. The field's thin-wall sizing stays off: a diagnosis run of the 27
  bodies that had not meshed, in four settings (`MITCAD_MESH_WALL_FACTOR`
  3 or 0, `MITCAD_MESH_INSERTIONS` from the body or 50 000), meshed 24 or
  25 of them in each; at three times a wall's thickness parts-4dfde390
  asked 92 000 elements instead of 12 000, dataset-70aa160f and
  dataset-d797542c 78 000 to 81 000 instead of 14 000 to 15 000, each six
  times as long (mitcad#5585, `core/tetmesh/README.md`).
- **Not meshed in 120 s in every setting** (dataset-8861e99f,
  parts-7c8503b1, cases-88013c3b): stopped at the time limit, not refused,
  the walls playing no part. Their quality mesh was made within the limit;
  the diagnosis then sized the surface a second time for its size ratios
  (16 to 30 s, counted against the limit) and the last stage (mid-edge
  nodes and the element optimisation, 18 to 31 s) was cut off. The
  diagnosis now rebuilds the field from the run's own sized surface and
  does not count its own stage against the limit; the next run shows
  their own meshing time. Their elements are 1.6 to 2.4 times the
  reference's, driven by the curvature of small tori (r 0.5 to 1 mm) and
  free-form faces.
- **Two reference bodies' remeshed surfaces cross themselves**
  (nist-95a775b1, parts-5016834f: a collapse along an edge 0.035 mm from
  another sheet); they fell back to splits and flips and were refused as
  before. A collapse or move is now checked against the nearby triangles
  of other sheets, not only its own ring (`surface_sizing.rs`, `Near`);
  their next run shows whether they mesh.
- **Element counts** stay 1.3 to 2.5 times the reference's: the meaning
  of `max_size` (above).

## The full set in the Windows VM, and the causes left (mitcad#5558)

`compare-all.ps1` at simulation 9d78ccdf9f, 120 s per body: every one of
the 52 bodies meshes; 22 are no worse than the reference, 30 worse. By
cause, each group with a follow-up ticket of its own:

| Cause | Bodies | Follow-up |
|---|---|---|
| Thin walls: coarser than the reference, flat elements across walls, the thin-wall sizing off | parts-4dfde390, parts-6a3ec106, parts-d7b461b4, dataset-b025105b, parts-03c864d8 | mitcad#5948 |
| The worst element where no move, flip or interior split reaches it (boundary edges, fixed corners, free-form faces, above the split's 0.2) | nist-5e30f090, parts-679f1ca7, parts-ad435ec7, parts-5016834f, parts-9166582e, parts-3d243ca9, parts-e57f3bb9, parts-843a4b63, models-7c30bb48, models-fc08b12c, design-08b70d3a, cases-88013c3b, dataset-cb8fdee5, dataset-3f2e8466 | mitcad#5949 |
| Mean radius ratio 0.4 to 2.5 % lower: connectivity the smoothing cannot change, flips judged by the minimum only | parts-a7edd299, design-3a5cefe3, design-08b70d3a, design-a023be08, design-0757d788, cases-f9a2f779, models-fc08b12c | mitcad#5950 |
| The mesh's volume further off the body's | dataset-70aa160f, dataset-d797542c, nist-95a775b1, models-ae36508b, parts-ad435ec7, parts-a7c531eb | mitcad#5951 |
| Seven faces lost | dataset-8861e99f | fixed here: the surface remeshing never collapses the last triangle of a face (`surface_sizing.rs`, `last_of_face`); the next run shows it |

parts-1693fbda is no worse now and is off `known-worse.txt`; the other
bodies there name their follow-up.

## The ctest in the Windows VM round (mitcad#5962)

At f5361a6b86 all 52 bodies mesh, 23 are no worse and 29 worse, each of
the 29 in mitcad#5948 to mitcad#5951. dataset-8861e99f keeps every face
since f5361a6b86 (184 234 elements, worst radius ratio 0.0588 against the
reference's 0.0112) and is off `known-worse.txt`. It took 110 s there,
more than the ctest's 90 s per body and the 40 s `check-cases.txt` admits,
so it is off `check-cases.txt` too: compare-all compares it. The other 12
took 60 s together. The VM round sets `MITCAD_MESHER_REFERENCE` to the
reference folder in the VM, so `cli.mesher_reference` runs there; until
then it was skipped in every round.

## Sizes along the short edges (mitcad#5948)

The reference mesher limits the size along every edge of the body to the
edge's length (one segment per edge by default) and grades from there.
The analysis mesher now does the same: `fieldcraft.rs`'s
`SEGMENTS_PER_EDGE` (1) adds a local size round each edge shorter than
the study's size. Before, the field was the study's size there, and a wall
thinner than the size was filled with flat elements across it. The edges
are read from the faces of the body's triangles, so the seams of closed
faces are not among them. The thin-wall sizing (`WALL_FACTOR`) stays off:
it refined the whole of a thin plate's faces, while this refines only
round the short edges. The diagnosis names the new source "short edges".
`MITCAD_MESH_EDGE_SEGMENTS` sets another count for comparisons (0 turns
it off). Measured: not yet. The first VM comparison after this change
shows whether the five thin-wall bodies are no worse and whether any
other body got worse or slower. `thin-walls.txt` lists the five bodies,
for `compare-all.ps1 -Cases`.

In the VM round at 9dc91185cf, the first with the reference folder set,
`cli.mesher_reference` ran its 12 bodies in 96 s (60 s at f5361a6b86
without the edge sizing) and failed on one body not listed:
models-48880139, "0.08 % of the elements have a radius ratio under 0.3,
the reference's 0.06 %". At f5361a6b86 it was no worse (16 085 elements,
worst radius ratio 0.191 against the reference's 0.167). The only change
to the mesher in between was the edge sizing, whose graded elements round
the short edges have their corners on the boundary. The worst element is
still better than the reference's, but a few more elements now stay
between 0.2 and 0.3, where only node moves and flips act (the split
starts below 0.2). That is mitcad#5949's cause, so the body is listed
there.

The same run printed "12 of 12 bodies have no stored results": the
stored set was written before the tool had `--cli`. So the test compares
the mesh statistics alone, not the finite element results of
mitcad#5180. Writing the set again with `--cli` (the same `list.tsv` into
a fresh folder, with a `mitcad-cli` build of the simulation branch, then
copied to the VM's `C:\dev\mesher-reference`) adds them. Each body's
solve then adds to the test's time, so `check-cases.txt` is to be chosen
again.

## The worst elements on the boundary (mitcad#5949)

`optimize.rs`'s split now also reaches edges on the boundary where its new
node can stay on it: an edge inside one plane face (the node moves in the
face's plane, and both boundary triangles along the edge are split with
it) and an edge where two plane faces meet (the node moves along their
line). Splits start below a radius ratio of 0.3 (`SPLIT_BELOW`, was 0.2),
since the share of elements under 0.3 is one of the checks, and the mesh's
16 worst elements (`WORST_SPLITS`) are always tried, for bodies whose worst
element is above that (design-08b70d3a). A split is still made only where
it raises the smallest radius ratio round its edge.

Not reached yet: edges on curved faces and on curves between them (their
elements have curved mid nodes, and the flips and splits take straight
elements only), and nodes on free-form faces, which never move. Which of
the fourteen bodies' worst elements these hold is for `diagnose.py` to
show. Measured: not yet. The next compare-all shows it.

## Flips for the mean radius ratio (mitcad#5950)

Until 57a5cd440a the flips (2-3, 3-2, edge removal, boundary edge removal)
were made only where they raised the smallest radius ratio among the
elements they replace. Since then a flip that keeps the smallest no lower
than it was, or than 0.5, and raises the mesh's mean is made too. At
b642cc09d8 that brought the seven bodies part of the way: models-fc08b12c
is no longer worse in the mean, the six others are 0.0013 to 0.0085 below
the reference (parts-a7edd299 0.8026 against 0.8111, design-08b70d3a
0.8447 against 0.8490).

What still held the mean, and what was done (`optimize/goal.rs`,
`optimize/multi_face.rs`):
- **Flips that gave the mean away.** A flip that raised the smallest radius
  ratio was made whatever it did to the mean, also from 0.70 to 0.71. Now
  the smallest counts only below a floor: 0.5, or the body's worst
  plus 0.05 where that is higher. Above the floor a flip is made only for
  the mean, and leaves no element below the floor.
- **The choice among the triangulations of a ring.** Edge removal chose the
  one with the largest smallest radius ratio. In the unit test's ring of
  five that one has a mean of 0.703, and another, its smallest only 0.024
  lower, 0.802. Above the floor the one with the largest sum is chosen.
- **Multi-face removal** (Klingner and Shewchuk): two to five faces between
  the same two corners taken out together, the 4-4 flip with two.
- **Node moves for the mean.** A node whose worst element is above the
  floor moves to raise the sum of its elements' radius ratios, not to lower
  the sum of their inverses, which its worst element dominates.
- **The smoothing threshold of 0.9 stays.** A node whose elements are all
  above it is above every reference body's mean already.

design-08b70d3a, design-0757d788 and design-a023be08 are plain boxes
(30 x 10 x 10, 20 x 10 x 10 and 10 x 10 x 10 mm), so a crate test
(`core/tetmesh/tests/mesher/mesh_bodies.rs`) meshes the first without the
kernel and asks for the reference's mean. Measured: not yet. The next
compare-all shows the seven bodies' means, whether any other body got
worse, and the time (criterion 3).

## Where a mesh's volume is off (mitcad#5951)

Six bodies' meshes are further off the body's volume than the reference
mesh (dataset-70aa160f 9.18 % against 2.23 %, dataset-d797542c 7.26 %
against 0.11 %, four more below 1 %), and the comparison printed nothing
that says why. Each body's line now has a second line, `mesh: ...`, and
`results.tsv` has six more columns at its end:
- the volume difference (a fraction of the body's volume);
- the node distance (the largest distance of a boundary node from its
  face's surface: the exact one where analytic, the reference
  triangulation on free-form faces);
- the curved edges kept straight and the boundary nodes left off their
  surface for their elements' validity;
- the faces lost;
- the mesher's notes, including one when the remeshed surface was left
  out because it crossed itself (`fieldcraft.rs`'s `UNRELAXED_NOTE`; the
  query `simulation_mesh_body` now answers `notes`).

The cause is not fixed yet: the code alone does not show it. The mid
nodes on free-form faces already go onto the reference triangulation
(`curved.rs`), so a deficit of 7 to 9 % is more than chord error. A part
of the body missing from the mesh, or many straightened edges, is the
likeliest. The next compare-all's `mesh:` lines say which; the face areas
of the mesh against the body's are the next step if neither shows.

What the `mesh:` lines showed at 9607b75474: the two bodies' meshes are
larger than the bodies, not smaller (+7.80 % and +7.40 %), with no face
lost. They have 3491 and 2567 edges straightened and 1327 and 1133
boundary nodes the volume mesher could not snap onto their surfaces.
Bodies no worse in volume have almost none (dataset-be474df8: 0 and 0).
So the cause is boundary points left on chords of the kernel's facets.
The sizing's splits put a point in the middle of an edge, and the
smoothing put a point back on its surface only where its move kept the
triangles' angles. The volume mesher's snap failed where an element across
a thin wall would turn over, and its curved edges were kept straight for
validity. On the concave faces of a thin wall (bores, inner fillets) a
chord lies outside the body, hence the excess.

Two fixes:
- **The sizing snaps (`surface_sizing.rs`, `Work::snap`).** After the
  remeshing rounds, every point inside a face, or on an edge between
  faces, goes onto the face's exact surface or the edge's curve, where its
  triangles keep their way and cross no other sheet. The diagnosis counts
  them as `snapped`.
- **Straight edges are backed off, not left straight (`curved.rs`).** An
  edge the volume mesher kept straight on a curved analytic surface, or on
  the curve between two analytic surfaces, now goes onto it. Where an
  element would be invalid it is backed off half or a quarter of the way,
  as the free-form faces' edges already were. Only those still short count
  as straightened.

Measured: not yet. The next compare-all shows the two bodies' volumes,
the straightened and unsnapped counts, and whether the other bodies moved.

## Splits round curved elements (mitcad#5949)

At 9607b75474 the bodies still worse in the worst element (cases-88013c3b
largest dihedral 172° against 159°, dataset-cb8fdee5, dataset-3f2e8466)
have hundreds to thousands of curved boundary edges. The flips and splits
took straight elements only, so a worst element with a curved face was
never reached. The split now also takes an interior edge round elements
with curved mid nodes. Each new element keeps the mid nodes of the edges
there are, and is kept only when it is valid by FieldCraft's certified
tet10 test. A boundary edge is still split only round straight elements.
Measured: not yet.

## The full set at b642cc09d8, and what follows from it (mitcad#5951, mitcad#5585)

Of the 52 bodies 35 are no worse than the reference, 16 are worse and one
(dataset-8861e99f) was not meshed within 120 s. Off `known-worse.txt`, as
they are no worse now: parts-d7b461b4 (mitcad#5948), parts-e57f3bb9 and
models-48880139 (mitcad#5949). netgen-screw is new in `check-cases.txt`
(2 s): the volume of a face on a torus's inner sheet and of a cone beyond
its apex.

- **nist-95a775b1's volume** (0.37 % above the body's, the reference's
  0.04 %): its farthest node, 1.8599 mm off its face, is the middle of a
  straight edge across a whole 90° bend of 6.35 mm. The same distance over
  the radius (0.293) shows in parts-5016834f and cases-88013c3b on 1 mm
  fillets. Such edges are now split at the surface (`core/tetmesh/README.md`,
  "Edges across a whole bend split at its surface").
- **Time.** dataset-8861e99f took 110 s at f5361a6b86 and more than 120 s
  since 9607b75474. About 30 s of it was the surface's sizing, which is
  faster now; the wall thicknesses, new at b642cc09d8 and looked for at
  every point of the surface twice, are looked for once, only at concave
  points and only as far as they matter (the same README, "The surface's
  sizing made faster").
- **Thin walls** (mitcad#5948): parts-4dfde390, parts-6a3ec106,
  parts-d7b461b4 and parts-03c864d8 are no worse with the sizes along the
  short edges alone, at 94, 97, 26 and 11 s; `WALL_FACTOR` stays 0.
  dataset-b025105b is worse in its worst element only (0.073 against
  0.188), its share of flat elements no longer: a body of free-form faces,
  whose worst element is mitcad#5949's.

Measured: not yet. The next compare-all shows nist-95a775b1's volume, the
time and elements of dataset-8861e99f and of the bodies near the limit
(parts-7c8503b1 117 s, cases-88013c3b 114 s, parts-833dad31 106 s,
parts-5016834f 103 s), and that no other body's worst element got worse by
the splits.

## The worst elements on curved and free-form faces (mitcad#5949)

At b642cc09d8 nine bodies' worst elements are below the reference's.
Their faces and the edges kept straight for validity:

| Body | Worst radius ratio (ours / reference) | Faces: plane / other exact / free-form | Edges kept straight | Nodes off their surface |
|---|---|---|---|---|
| parts-ad435ec7 | 0.078 / 0.182 | 82 / 50 / 32 | 245 | 6 |
| parts-9166582e | 0.155 / 0.193 | 8 / 6 / 7 | 3 | 0 |
| parts-3d243ca9 | 0.196 / 0.262 | 47 / 80 / 4 | 1317 | 511 |
| models-fc08b12c | 0.019 / 0.116 | 4 / 16 / 2 | 16 | 1 |
| design-08b70d3a | 0.4998 / 0.5244 | 6 / 0 / 0 | 0 | 0 |
| cases-88013c3b | 0.028 / 0.039 | 40 / 79 / 33 | 2178 | 394 |
| dataset-cb8fdee5 | 0.088 / 0.173 | 36 / 0 / 74 | 1028 | 0 |
| dataset-3f2e8466 | 0.0007 / 0.0069 | 39 / 10 / 0 | 127 | 59 |
| dataset-b025105b | 0.073 / 0.188 | 1 / 3 / 16 | 412 | 0 |

Three things in the code held an element at such faces:
- A boundary edge was split only on plane faces among straight elements.
  Now a boundary edge of a weak element is split on any face and on the
  curve between two (`optimize/boundary.rs`, `split`).
- The nodes of free-form faces never moved. Now they move on the
  reference triangulation, where an element round them is below 0.3 (each
  try looks the triangulation up, so not everywhere).
- An edge kept straight fixed both its ends. Now the corners of the
  weakest elements move with such an edge, which stays as straight as it
  was (`lift`), and for the worst element round them rather than for all.

design-08b70d3a is a 30 x 10 x 10 mm box, so only the last of these acts
on it: the test
`a_boxes_mean_and_worst_element_are_no_worse_than_the_reference_meshers` meshes
the same box and holds it to the reference's 0.5244.

Which of the three held each body's own worst element was not measured.
From now on each body's `worst elements:` line in the comparison says it:
the three worst elements of the finished mesh, what their corners lie on
and how many of their edges are inside, on a face, between two faces and
kept straight (`diagnose.py`'s worst elements are those before the
improvement). A worst element whose four corners are all `corner` can only
be split or flipped; one with short edges would need them collapsed, which
the improvement does not do.

Measured: not yet. The next compare-all shows the nine bodies' worst
elements and the time these operations add to the bodies near the limit.

## The full set at 4c0df99a93, and what follows from it (mitcad#5949)

Of the 52 bodies 32 are no worse than the reference, 16 are worse and four
were not meshed within 120 s (parts-7c8503b1, parts-833dad31, cases-88013c3b,
dataset-8861e99f). At b642cc09d8 it was 35, 16 and one.

### The bodies that got worse

The boundary nodes left off their surface say where it comes from. Only the
splits of edges across a bend (mitcad#5951, new in this run) leave new ones:

| Body | Nodes off, b642cc09d8 / now | Edges straightened | Worst radius ratio | Seconds |
|---|---|---|---|---|
| netgen-screw | 91 / 139 | 11 / 291 | 0.324 / 0.028 | 2 / 3 |
| nist-e081d518 | 44 / 386 | 106 / 394 | 0.426 / 0.023 | 38 / 49 |
| nist-95a775b1 | 132 / 741 | 546 / 901 | 0.172 / 0.030 | 78 / 80 |
| nist-5e30f090 | 323 / 2 616 | 720 / 2 900 | 0.364 / 0.007 | 91 / 115 |
| models-7c30bb48 | 395 / 3 342 | 1 078 / 3 722 | 0.364 / 0.021 | 37 / 67 |
| models-ae36508b | 17 / 569 | 52 / 620 | 0.433 / 0.009 | 8 / 11 |
| models-48880139 | 57 / 595 | 124 / 696 | 0.399 / 0.049 | 8 / 12 |
| models-bbe74e96 | 84 / 421 | 216 / 588 | 0.006 / 0.021 | 37 / 52 |
| design-62b30ee8 | 8 / 133 | 24 / 183 | 0.365 / 0.016 | 16 / 20 |
| parts-3d243ca9 | 511 / 1 738 | 1 317 / 1 997 | 0.196 / 0.082 | 71 / 82 |

No body without such nodes at b642cc09d8 is among those worse than the
reference with straightened edges now. The cause is in
the splits' measure, and the edges they were for were not mended either: the
farthest nodes of nist-e081d518, nist-95a775b1 and nist-5e30f090 stayed
2.928, 1.860 and 0.930 mm off, `1 - cos 45°` of their bends' radii. Both are
in `core/tetmesh/README.md`, "Edges that need no split, hollows taken out,
angles kept".

### The 16 worse, by what holds their worst elements

| Group | Bodies | Cause |
|---|---|---|
| A triangle on a cylinder or torus with its edges kept straight | netgen-screw, nist-e081d518, nist-95a775b1, nist-5e30f090, models-7c30bb48, models-ae36508b, models-48880139, design-62b30ee8, parts-ad435ec7, parts-3d243ca9, parts-843a4b63 | The splits above (parts-843a4b63's nodes off did not grow, 15 / 11, but its straightened edges did, 1 050 / 1 185). parts-3d243ca9 and parts-843a4b63 also have elements with all four corners on one cylinder and one edge inside: in the hollow. parts-ad435ec7 and parts-3d243ca9 were worse before the splits too, so they may keep a second cause. |
| At the body's edges, whose length is far below the element size | models-bbe74e96 (0.023 mm at 6.4 mm), parts-03c864d8 (0.35 mm at 50 mm), dataset-3f2e8466 (1.1 mm at 18 mm) | models-bbe74e96 was no worse before the splits. parts-03c864d8 is worse in its smallest angle alone (0.05° against 0.12°), which the improvement did not look at. dataset-3f2e8466 has 8 % of its elements under 0.3, before the splits too: not known, see below. |
| A box, its smallest angle alone | design-08b70d3a (23.76° against 28.98°; its worst radius ratio is 0.570 against 0.524) | The improvement did not look at angles. |
| Free-form faces | dataset-cb8fdee5 | Probably nodes that slid round bends (farthest node 0.76 to 2.28 mm since the nodes of such faces move). Why its worst element has all six edges on the boundary (0.011) is not known. |

### The four not meshed

The time limit, not a refusal. The parts of the time were not in the output.
Two things point at the improvement after the volume mesher, which every part
of mitcad#5949, 5950 and 5951 added to:

- Before them it already took 24 to 31 s of the 100 to 120 s on
  parts-833dad31 and cases-88013c3b (the diagnosis of mitcad#5585, stage
  "Elements").
- It tried every weak element again in each round, a descent for each of its
  edges. The bodies whose share of weak elements grew most took longer
  (models-7c30bb48 30 s, nist-5e30f090 24 s). It is not the whole of it:
  dataset-70aa160f and dataset-d797542c took 21 and 18 s longer with no node
  off and no edge straightened, for a reason not known.

Now nothing is tried twice, and the cascade of splits is gone. Each body's
`stages:` line says the time of each part, that of a stopped body too.

Measured: not yet. The next compare-all shows:

- the first table's bodies back to their nodes off and worst elements of
  b642cc09d8 or better, and the farthest nodes of the three bodies on their
  bends;
- design-08b70d3a's and parts-03c864d8's smallest angles;
- the four bodies meshed, or their `stages:` lines;
- `poor elements:` of dataset-3f2e8466 and models-bbe74e96: with most of them
  needles, a short edge has to be collapsed, which the improvement does not
  do; dataset-cb8fdee5's `worst elements:`.

## The full set at e96fd12dfc, and what follows from it (mitcad#5949)

29 bodies are no worse than the reference, 20 are worse and three were not
meshed within 120 s. At 4c0df99a93 it was 32, 16 and four. 10 bodies got
better and 13 worse.

### The 10 that got better

| Bodies | What did it |
|---|---|
| design-62b30ee8, models-48880139, models-ae36508b, nist-5e30f090, nist-95a775b1, nist-e081d518, parts-3d243ca9, parts-843a4b63 | The bends: an edge's span measured on its surface, the hollows of concave faces emptied, a node put onto its surface with straight edges. Nodes off their surface: 133, 595, 569, 2 616, 741, 386, 1 738 and 11 before, 0, 0, 0, 0, 2, 0, 1 and 0 now. |
| parts-833dad31 | The time: 119 s, over 120 s before. |
| parts-03c864d8 | The angles: its smallest was its one failure. |

### The 13 that got worse

cases-cb955806, cases-f9a2f779, dataset-b025105b, design-0757d788,
design-3a5cefe3, design-a023be08, models-fc08b12c, parts-1693fbda,
parts-7f413a67, parts-9166582e, parts-a7edd299, parts-d306eede and
parts-d7b461b4: the angle guard. Ten have no straightened edge and no node off
its surface in either run, and the other three as many straightened edges as
before (within 5), so the changes at bends did not act on them; what was tried
in vain and the hash maps change no result. That leaves the guard. Plain bodies
that stayed no worse show the same: nist-a5abfea4's worst radius ratio went from 0.553 to
0.346, parts-12951091's from 0.520 to 0.350, and their moves ended sooner,
because they were refused.

A copy of the moves, flips and splits in Python on small jittered boxes (480
to 750 elements) agrees. On two of 750 elements the old guard ended at a mean
of 0.853 and 0.846, no guard at 0.858 and 0.860, and the floors of now at 0.860
and 0.858. On four of about 480 the moves for the angles raised the smallest
angle by 0.7° to 2.7° and changed the mean by at most 0.004. The copy does not
have the volume mesher's own start, so it shows the direction, not a body's
numbers.

Two orders of the passes are not both run on a copy. Only the guard differed
between the two runs on bodies without bends, and with it no body but
parts-03c864d8 passed that had failed without it; the moves for the angles are
for that one. A second run would add the improvement's time again, over 48 s on
cases-88013c3b before its moves were made parallel.

### The seven worse in both runs

| Body | What is left | Cause |
|---|---|---|
| design-08b70d3a | Worst 0.480 / 0.524, mean 0.813 / 0.849 | The guard, above. Its smallest angle, which failed without the guard, is now held at 30°, or at the volume mesher's own where that is smaller. |
| models-7c30bb48, parts-ad435ec7 | Largest angle 155.5° / 153.8° and 155.5° / 153.0°; parts-ad435ec7 also worst 0.122 / 0.182 | The moves for the angles now try the largest too. Not known whether that is enough. |
| models-bbe74e96 | Mean 0.6533 / 0.6547, 9.59 % / 8.57 % under 0.3 | Body edges of 0.023 mm at 6.4 mm: needles there. The guard may hold the mean. |
| dataset-3f2e8466, netgen-screw | 6.7 % and 9.2 % under 0.3, 22 and 42 nodes off their surface | On netgen-screw most are needles on its tori. Moves and splits do not remove a needle; its short edge would have to be collapsed. The improvement does that now (`optimize/collapse.rs`), at nodes inside the body, inside a face and along an edge; not measured yet. |
| dataset-cb8fdee5 | Worst 0.011 / 0.173, a node 2.28 mm off | Of the node: an edge across a free-form bend (below). Of the worst element: not known. |

### The three not meshed

The time, not a refusal. Seconds until the limit:

| Body | Surface and first tetrahedra | Volume mesher | Moves of the nodes | Stopped in |
|---|---|---|---|---|
| cases-88013c3b | 8.9 | 60.3 | 43.1 | the third round |
| parts-7c8503b1 | 10.8 | 64.0 | 31.3 | the first round |
| dataset-8861e99f | 18.2 | 65.7 | 30.0 | the first round |

The moves ran on one core of sixteen. In parallel they should take a few
seconds, which leaves these bodies at about 90 to 100 s; that is an estimate.
The volume mesher's 60 s are its own ten improvement passes for the most part,
and are as they were (below).

Measured: not yet. The next compare-all shows:

- the 13 bodies no worse again and the 10 still so, design-08b70d3a with them;
- the three bodies meshed, and `moves` in every `stages:` line much shorter;
- `undone` in a `stages:` line where a pass was put back: with it on many
  bodies, the operations' own floors miss something the measures see;
- the largest angles of models-7c30bb48 and parts-ad435ec7.
- the farthest node of dataset-cb8fdee5 well under 1 mm;
- `short-edges` in the `stages:` lines, and fewer `needles` in the
  `poor elements:` of netgen-screw, dataset-3f2e8466 and models-bbe74e96.

### The node of dataset-cb8fdee5

It was 2.27996680238995 mm off its face at 4c0df99a93 and, to the last digit,
at e96fd12dfc, though the whole improvement was another one: it is there
before the improvement. The body has 36 plane and 74 free-form faces and no
other; its bends and fillets are splines of 1.13 to 6 mm radius. By the
geometry of a chord, 2.28 mm is the middle of an edge across 103° of a bend of
6 mm, 114° of 5 mm or 129° of 4 mm. On its large faces (100 mm and more) it
would take an edge of 42 mm at an element size of 16 mm. So it is what
mitcad#5951 found on cylinders: the volume mesher leaves one edge across a
whole bend. The step that splits such edges passed over free-form faces, and
the finish could not curve the edge that far. The step takes them too now.

The worst element's edges are 0.07 to 0.75 mm long, so it is not at that edge;
the collapse of short edges did not reach it. What it is, is below ("The full
set at 995eb523d8").

### The volume mesher's own time

Read, not measured (the times are the diagnosis runs' of mitcad#5585). On the
largest bodies each of the ten improvement passes takes 3 to 5 s, a refinement
round up to 7 s and the last snap 4 to 8 s, all on one core.

| Part | On several cores with the same mesh | Done twice |
|---|---|---|
| The scans of all elements' quality | Yes, but each takes about 0.02 s | Five to six times per pass; the ones after a step that changed nothing could be left out, for as little |
| The smoothing of the nodes | Yes: a node waits only for its neighbours of a lower number, so nodes that wait for none may go at once. The nodes on the boundary have to keep their order, as each also reads the surface's index of others | No |
| Flips, collapses and insertions | No: each changes what the next one finds | No |

All of it is in the vendored `third_party/fieldcraft`, whose files
`tests/mesher/vendored.rs` holds to their published hashes, so the smoothing
would have to be changed there first. Fewer passes would be another mesh:
nearly every body uses all ten. `MITCAD_MESH_IMPROVE_PASSES` sets the number
for a comparison run.

Since mitcad#7201 `core/tetmesh` has the smoothing, the scans and the choice
of the flips worth a try on several cores, in files of its own beside the
vendored ones, with the same mesh ("The mesh of a lattice on several cores" in
its README). The insertions are still made one after another.

## The full set at 995eb523d8, and what follows from it (mitcad#5949)

41 bodies are no worse than the reference, seven are worse and four were not
meshed within 120 s. At e96fd12dfc it was 29, 20 and three. 14 bodies are no
worse now that were: 11 of the 13 that the angle guard had made worse, and
design-08b70d3a, parts-ad435ec7 and models-bbe74e96. parts-843a4b63 is worse
and was not, and parts-833dad31 is not meshed any more. Of the check's cases
only netgen-screw is worse, so `known-worse.txt` is empty.

### The seven worse

| Body | Worse by | Cause | Now |
|---|---|---|---|
| netgen-screw | Worst 0.252 / 0.266, smallest angle 11.2° / 12.8° | The volume mesher took the domed head for the outer sheet of its torus and moved its nodes there, 0.5 to 1.2 mm off. Nine nodes stayed up to 0.62 mm off, and the four worst elements are on the head. | Each face is handed over as the sheet it lies on |
| parts-843a4b63 | Smallest angle 12.9° / 18.3°, largest 149.7° / 149.5° | An element with three sides on one cylinder, all six edges on it | Its lone node is taken out |
| models-7c30bb48 | Smallest angle 15.2° / 15.6° | The same | The same |
| dataset-cb8fdee5 | Worst 0.009 / 0.173, all angles | The same on a curved edge between two faces: two of its edges on that edge and four on the faces, its largest angle, 168°, the turn of the edge | The same |
| parts-9166582e, models-fc08b12c | Worst 0.162 / 0.193 and 0.070 / 0.116 | One element at a body corner, between curved edges, whose connectivity no flip could change as flips took straight elements alone. From the elements' angles and the corners' in the STEP file; not seen in the mesh. | Flips at weak elements with curved edges |
| dataset-3f2e8466 | Worst 0.001 / 0.007, 2.5 % under 0.3 against 1.2 % | Two plane faces with corners of 0°, where a cylinder is tangent to a side. Needles between the cylinder and the plane there; two more elements are flat (177°) at curved edges. | The flips may reach the flat ones; the needles at the cusps are not solved |

### The four not meshed

parts-7c8503b1, parts-833dad31 (119 s before), cases-88013c3b and
dataset-8861e99f. Their volume mesher takes 60 to 68 s, and the moves of the
nodes still 27 s in the first smoothing of two of them, 31 and 30 s before
they were made parallel. The nodes' places were found in parallel, but the
certified test of the elements round each moved node ran on one thread. It
runs with the places now. By that the four should take 95 to 117 s, an
estimate; dataset-8861e99f is the one nearest the limit.

Measured: not yet. The next compare-all shows:

- netgen-screw's farthest node well under 0.6 mm, and it no worse;
- no element with `edges_inside` 0 among any body's `worst elements:`;
- parts-9166582e and models-fc08b12c no worse, or their worst elements;
- `moves` of the four bodies a few seconds each, and the four meshed;
- the 41 still no worse.

## The full set at 0742028211 (mitcad#5949)

47 bodies are no worse than the reference, five are worse, and all are meshed
within 120 s. At 995eb523d8 it was 41, seven and four not meshed. The slowest
is dataset-8861e99f with 114 s; the next, parts-833dad31, takes 102 s.
netgen-screw's worst element went from 0.252 to 0.626 and its farthest node
from 0.62 mm to its face; parts-843a4b63 went from 0.277 to 0.500 and
models-7c30bb48 from 0.374 to 0.495.

| Body | Worst radius ratio, reference's | Nodes off their surface |
|---|---|---|
| parts-9166582e | 0.162 / 0.193 | 10 |
| models-fc08b12c | 0.080 / 0.116 | 41 |
| cases-88013c3b | 0.028 / 0.039, largest angle 168.6° / 159.4° | 5 |
| dataset-cb8fdee5 | 0.038 / 0.173, all angles | 18 |
| dataset-3f2e8466 | 0.002 / 0.007, all angles, mean, 2.2 % under 0.3 against 1.2 % | 16 |

What they have in common is the last column. All five have boundary nodes left
off their surface. Of the 47 others 42 have none. The moves of the worst
elements could not move such a node (see "Nodes off their surface slide beside
it" in `core/tetmesh/README.md`); now they can. That the worst elements are at
these nodes is inferred from the counts, not seen in a mesh. `worst elements:`
therefore says where each corner is (`at`) and how far off its surface (`off`)
from now on.

Tried on paper and left out:

- A new node in the middle of a weak element, the elements round it replaced
  (vertex insertion with a cavity). On twelve small meshes with their boundary
  nodes held it never raised the worst element beyond what the moves, flips and
  edge splits reach.
- A lower floor for the angles. Two elements of parts-9166582e stop just above
  the body's smallest angle (16.4549° and 16.4544° against 16.4543°, the
  reference's is 7.9°), so that floor holds its worst element. The second worst,
  0.166, is not at it, so the body would still be worse.

Not solved: the elements under 0.3 of dataset-3f2e8466 (about 520 of 23 367). Most
are needles between a cylinder and the plane it touches at a corner of 0°.

Measured: not yet. The next compare-all shows:

- in `worst elements:` of the five, `off` above 0 at a corner, or not: then the
  cause is another one, and `at` says where on the body to look;
- fewer nodes unsnapped on the five, and their worst radius ratios higher;
- the 42 bodies without such a node with the same meshes as before;
- dataset-8861e99f still within 120 s.

## The full set at 24df8e74c5 (mitcad#5949)

48 bodies are no worse than the reference, four are worse, and all are meshed
within 120 s. parts-9166582e is no worse any more. The worst elements' places
show what the four have in common, and that it is not what was thought before:
only two of them have such a corner off its surface, by 0.0002 to 0.003 mm (on
the free-form faces of the two others that is not measured). Their worst elements have a flat triangle, of 146° to 176°, and most
are as good as any element on that triangle can be.

| Body | Worst, reference's | Place | Its triangle allows |
|---|---|---|---|
| models-fc08b12c | 0.1030 / 0.1161 | A corner of 4.75° on a plane face between a circle and a thread's edge, the first nodes at 0.75 and 0.97 mm | 0.1075 |
| cases-88013c3b | 0.0281 / 0.0393, largest angle 168.6° / 159.4° | A corner of 2.24° between two circles on a sphere of 1 mm, the first nodes at 0.18 and 0.37 mm | 0.0289 |
| dataset-cb8fdee5 | 0.0521 / 0.1729, all angles, 0.0109 % under 0.3 against 0.0081 % | A tip of 21.9° of a free-form face, two nodes of the face side by side in 0.2 mm of its width | 0.0705 |
| dataset-3f2e8466 | 0.0023 / 0.0069, all angles, mean, 2.2 % under 0.3 against 1.2 % | A corner of 0° between a line and a circle of 30 mm, the first nodes at 0.59 and 0.70 mm | 0.0023 |

At cases-88013c3b's corner the nearer node lies at half of the circle's first
edge, 0.1837 mm of 0.3672: the volume mesher's refinement split that edge at its
middle and not the other curve's. That the others come from the same splits is
likely and not seen. What kept the improvement from mending them,
and what it does now, is in `core/tetmesh/README.md`, "Flat triangles, curves
between faces that touch".

### What the bodies' surfaces allow

The best radius ratio of any element at a corner of this angle, its two sides
there equally long:

| Body | Its sharpest corners at the worst elements | Best possible |
|---|---|---|
| models-fc08b12c | 2.78°, 3.36°, 4.75° | 0.135, 0.160, 0.219 |
| cases-88013c3b | 2.24° | 0.110 |
| dataset-cb8fdee5 | 21.85° | 0.697 |
| dataset-3f2e8466 | 0°: the circle's other end, 2.45 mm on and 0.1 mm off the line, gives 2.34° at the most | 0.115 |

No body's surface forbids the reference's worst element, so none is written off
here. Two are near their limit: models-fc08b12c's third worst, 0.1597, is at
0.1602 already, and at dataset-3f2e8466's 0° corner every shorter edge makes a
smaller angle, the edge's length over 60 mm (0.67° at 0.70 mm).

By the numbers of the reported elements alone, without the ones round them:

- models-fc08b12c: the node slid from 0.75 to 0.95 mm gives 0.227;
- cases-88013c3b: the node at 0.18 mm taken out and the others moved gives
  0.055, the largest angle 163.5°, so it may take a second node to bring that
  below the reference's 159.4°;
- dataset-cb8fdee5: each of the two nodes taken out takes one or two of the
  four worst elements with it; 0.128 and 0.250 are left for the others;
- dataset-3f2e8466: the node slid level with the other gives 0.020 and 0.034.

Tried on paper and left out:

- Equal distances of the first nodes from a sharp corner before the volume is
  meshed. The first tetrahedra need no split at such a corner (a model of
  their splitting rule at cases-88013c3b's corner made none for sides up to a
  third apart); the volume mesher's refinement makes the splits later.
- The corners of a worst element moved together. On the three elements of
  cases-88013c3b it reached 0.036, one after another 0.038.

Not solved: dataset-3f2e8466's mean and its elements under 0.3. By the kinds of
place at their corners most are in the wedge of 0° between a cylinder of 30 mm and a plane, 10 mm high at either end:
at a depth d it is d²/60 thick, 0.1 mm at 2.45 mm and 1.7 mm at 10 mm, so an
element there is either flat or as small as that. The reference mesh has 65
elements under 0.3 of 5 228, this one about 510 of 23 390.

Measured: not yet. The next compare-all shows:

- models-fc08b12c and cases-88013c3b above 0.116 and 0.039, and
  cases-88013c3b's largest angle;
- of dataset-cb8fdee5 whether at most 14 elements are under 0.3 (20 now), as
  its reference's share allows;
- dataset-3f2e8466 above 0.007 and its smallest angle above 1.4°; its mean and
  its share under 0.3 are expected to stay worse;
- where one is still worse, an angle of over 140° in its worst elements' places
  (`at`) or none: with none, the cause is another one;
- the other 48 no worse, and dataset-8861e99f within 120 s.

## The size field exact near small faces (mitcad#sim-mend-mesh)

`core/tetmesh/README.md`, "The size field near small faces". In the first
bundle check on it cases-cb955806 is no worse any more (0.352 against 0.281;
27 549 elements) and off `known-worse.txt`. parts-e57f3bb9 is worse again and
on it (mitcad#5949): one element of 8 682, at 0.233 against 0.338, lies at a
corner of the body with a triangle of 137° on a plane, between the corner and
a node on each of two edges. The field grows evenly there, without a jump: its
value is the smallest of the small faces' sizes grown by the distance, and
the grid's farther away. The triangle comes from where the surface's sizing
put the edges' nodes.

## The ctest's time (mitcad#6542)

In the bundle checks of 23 and 24.12.2026 `cli.mesher_reference` took 158 to
213 s for its 12 bodies, one after another, over the 100 s a test may take in
a check. The slowest were cases-cb955806 (53 to 77 s) and models-48880139 (18
to 32 s). By the `stages:` lines 68.2 of cases-cb955806's 77 s were
`volume-mesh`, FieldCraft's mesher ("The volume mesher's own time", above); the
other parts took 9 s, MitCad's own improvement most of it.

Two things changed; neither changes a mesh, a body or a comparison:

- **The compile settings of a debug build.** FieldCraft's crate was compiled
  in some 250 codegen units without LTO, so its loops called the small
  functions of its other modules for every element. It is one unit now, and it,
  `core/tetmesh` and `core/fea` are at `opt-level = 3` (`core/Cargo.toml`, the
  same settings as for mitcad#6539). A release build is not incremental and
  keeps its settings.
- **Four bodies at the same time** (`JOBS`, `tools/cli/mesher-reference-test.cmake`):
  the bodies are dealt out by the elements of their reference meshes to four
  workers, `tools/cli/mesher-reference-body.cmake`, and the test books four
  cores (`PROCESSORS`). The test cannot be shorter than its slowest body.

`compare-all` meshes one body at a time as before, so that its seconds per body
and its time limit are the body's own. `cmake -DJOBS=<n>` sets another number.

Measured: not yet. The next bundle check shows the seconds of each body in
`results.tsv` and the test's own.

## Narrow tips (mitcad#5949)

The corner of parts-e57f3bb9's worst element is not an ordinary one: on the
plane at z = −2.3 the line x = 3.5 touches the circle of 3.5 mm there, so the
face ends in a tip of 0°. The first node on the line lay 1.21 mm from the
corner, the first on the circle 1.71 mm, and the triangle between them has the
137°. That node could slide, against what was written before; an inner node
0.32 mm from it held it. What the mesher does now is in
`core/tetmesh/README.md`, "The nodes beside a narrow tip's corner are level".

From the places of the three worst elements alone, without the ones round them:

| First node on the line at | Worst element | The one beside it | The one at the inner node |
|---|---|---|---|
| 1.21 mm (as it was) | 0.233 | 0.313 | 0.329 |
| 1.40 mm | 0.309 | 0.340 | 0.141 |
| 1.50 mm | 0.348 | 0.341 | 0.026 |
| 1.71 mm (level) | 0.391 | 0.284 | turned over |

The reference has 0.338. The inner nodes were held where they were for these
numbers; they move now.

Equal distances of the first nodes before the volume is meshed were left out
earlier, for cases-88013c3b's corner, where the volume mesher's later splits
make the difference. Here the surface's sizing is taken for its cause, by the
distances: neither is half of an edge the size allows there. The finished mesh
is mended either way.

The other bodies still worse, by their worst elements at 8b0248afbc:

| Body | Its worst elements | Does the rule reach it? |
|---|---|---|
| models-fc08b12c | A tip of 4.75°, the nodes at 0.75 and 0.97 mm | Yes |
| cases-88013c3b | A tip of 2.24°, the nodes at 0.19 and 0.39 mm; the second worst is the next one along the curve | The worst, yes; its largest angle may stay above the reference's |
| dataset-3f2e8466 | A tip of 0°, the nodes at 0.50 and 0.55 mm; the worst lies between the plane and the cylinder and fills no tip | The second and third worst, not the worst |
| dataset-cb8fdee5 | At a tip of 21.9°, on a triangle with a node inside the free-form face | No: two nodes of the face lie side by side there |
| parts-843a4b63 | The three worst share one node, left 0.016 mm off its cylinder, among edges of 0.02 to 0.08 mm | No |

In the bundle check of 27.12.2026 parts-e57f3bb9 was still worse: 0.253 against
0.338 (8 135 elements). It has no finite element results, so it is off
`check-cases.txt` and `known-worse.txt` since mitcad#7358; compare-all compares it
with the others, and its next run shows `narrow-tips` in the `stages:` lines.

## What the estimate counts (mitcad#7760)

`cli.mesher_reference` failed on dev from 28.12.2026 on, five bodies' estimates
further off than `estimates.txt` allowed. The meshes had changed and the estimate
had not. Of the two changes of mitcad#7364 to the surface's sizing the first made
it: 461a764b4b, where an edge whose middle lies right beside a corner facing it
waits for the flips. bundle-dev-1334's checks of 27.12.2026 had that change
without the second (d9f6fbb0c5) and made the counts of today for every body;
the checks without either made the counts before.

The rule leaves other triangles, not many more: a box of 30 x 10 x 10 mm at
1.7 mm has 1,240 where it had 1,216, and 4,560 elements for 4,272. A cube of
10 mm at 0.87 mm, whose edges are halved evenly, has the same 3,072 as before
and the same 14,227 elements. These triangle counts are from a copy of the
sizing's rules in Python, apart from the mesher; with the estimate's own terms
added, the copy came within 2 % of the estimates that the checks had printed for
the four bodies below marked with a star, and gave those of the boxes. On the
5 mm plate parts-a7edd299, which is off the check's list, it was 6 % under.

It also showed why the estimates were low before the change too:

- **A thick body** has more elements the more triangles its surface has for each
  square of the size. The boxes have 2.30 and 2.56 of them, the cube 3.88, as
  its edges are halved to 0.72 of the size. The volume's count knew nothing of
  that, so the cube was 28 % low for a reason not known until now.
- **A thin wall** has 1.5 elements for each triangle of the finished mesh, and the
  estimate multiplied that by the triangles of the sized surface, which are
  about a quarter fewer.

So each triangle of the sized surface now counts for 1.95 elements, less what the
volume's count holds for it, and the volume for 0.84 of its regular elements.

In a thin wall that holds only where the refinement divides the elements it
starts from. bundle-dev-1357's check of 28.12.2026 counted 1.95 everywhere: the
bodies here came within their limits, but a plain plate of 60 x 40 x 3 mm at
5 mm, in a model test, was estimated at 1,263 elements and has 927. Its two sides
are divided alike, and by the copy none of the 876 tetrahedra it starts from is
one the refinement divides (`badness` in FieldCraft's `refine.rs`), so its prisms
keep their three tetrahedra, 1.5 for each triangle. The frame models-cc62c7c4 has
such tetrahedra at about a third of its walls' corners, and plates have smaller
sizes along their holes and narrow sides. So a thin wall's corner counts 1.95
where it touches a tetrahedron that is divided or a narrow face's smaller size
reaches it, and 1.5 elsewhere:

| Body | Estimated before | 1.95 everywhere, printed | Estimated now | Made |
|---|---|---|---|---|
| design-0757d788 | 7,857 | 8,250 | the same | 8,233 |
| design-08b70d3a | 4,145 | 4,589 | the same | 4,560 |
| design-a023be08 | 10,309 | 13,245 | the same | 14,227 |
| design-3a5cefe3 * | 6,490 | 7,417 | the same | 7,333 |
| models-cc62c7c4 * | 3,715 | 4,891 | about 4,500 | 4,738 |
| parts-b317ee17 * | 5,771 | 7,588 | about 7,200 | 7,473 |
| parts-1693fbda * | 4,579 | 5,724 | the same | 6,778 |
| netgen-screw | 2,092 | 2,545 | 2,200 to 2,545 | 2,755 |
| The plain plate | | 1,263 | about 980 | 927 |

"Estimated now" is the printed number less what the copy takes off for the walls
left as they are, not a run's. "The same" are bodies without walls thinner than
1.26 sizes. The screw, with its cones and rings, is not in the copy. No allowed
value was raised.
