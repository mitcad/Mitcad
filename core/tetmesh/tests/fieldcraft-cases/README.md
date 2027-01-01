# FieldCraft's verification cases as reference tests of our solver

mitcad#2630: FieldCraft's verification set (`tests/oracle/<case>/` of
https://github.com/tangency-labs/fieldcraft, commit
`70eb92014b1ed0a4239ae90ef80b6c23cdfb6aae`, 27.11.2026; MIT OR Apache-2.0,
Copyright (c) 2026 FieldCraft contributors, used under MIT; the licence
texts in `third_party/fieldcraft/`) has 124 cases: closed-form solutions
and published benchmarks, each a recipe of FieldCraft's commands
(`recipe.json`) and its reference values with tolerances and their
sources (`expected.json`). The cases of the analyses we have are copied
here (`recipe.json`, `expected.json`; FieldCraft's own accepted
results, `fixture.json`, are not: they are FieldCraft's, not references),
the recipes unchanged, and in `expected.json` the wording of `source` and
`reason` changed in nafems-fv32, nafems-le1, nafems-le5 and nafems-le10:
linear static analysis of solids (mitcad#2630), and since mitcad#3332 the
modal, buckling and heat cases of phases 2 and 3 of mitcad#1335. One value is
ours: the twist of `mh-straight-cantilever`, 0.03411 by Saint-Venant's torsion
of its bar instead of 0.03208 (mitcad#6634). These cases are the same at
release v0.9.1 (commit `e7b62333`, the vendored crates' from mitcad#3240),
which adds only electromagnetic and explicit cases, and at commit
`dbb53a53` (11.12.2026, the vendored crates' since mitcad#4667), which adds
30 cases (beam3, generalized plane strain, harmonic and implicit dynamic
steps, sections, ties of quadratic elements and more) and changes none of
the ones here. The block mesher and the transfinite grids it builds on are
the same at `dbb53a53`, so the meshes and the results below are too.

`tests/mesher/verification.rs` reads each recipe into `mitcad-fea`'s problems
(linear static, modal, buckling, steady heat conduction, thermal stress) with
a small interpreter of the commands these cases use, meshes it with
FieldCraft's block mesher (`fieldcraft_mesh::block`) in quadratic
tetrahedra, our one element (a case written for hexahedra keeps its
divisions, each cell cut into six tetrahedra), solves it with our solver
and compares every quantity with its reference and tolerance.
`status.json` says what each case is expected to do; the test fails when
a case does otherwise (the cases with `converged`, whose own mesh is too
coarse, are judged refined instead, see below) and prints the table of
every quantity
(`cargo test -p mitcad-tetmesh --test mesher fieldcraft -- --nocapture`).

How the interpreter reads what the static cases do not use: a block meshed
apart (`"merge": 0`) is a body of its own (bodies share no nodes), joined
to the others only by a tie (`interaction.tie`, our perfect bonded
contact); each body takes its section's material; `solve.frequency` is our
modal analysis (the lowest modes, consistent mass), `solve.buckle` our
linear buckling of the step's loads; `solve.heat` our steady heat
conduction (held temperatures, `surface_flux`, `convection` and
`radiation` loads, the temperature scale and the radiation constant of
`model.units`), the heat each load carries into the bodies reported as
`heat_flows` with the loads in the order of their names; a `temperature`
load of a static step is our thermal strain, from the temperature mapped
by `model.initial_field.map` when there is one, else from the material's
reference temperature.

## The cases run here

The first run's results (bundle check of 30.11.2026), ours against the
reference:

| case | result | ours / reference |
|---|---|---|
| cantilever-tet10 | pass | tip −4.0233 / −4.024; reaction 1 / 1 |
| patch-tet10 | pass | displacements and stresses exact |
| lame-cylinder | pass | bore 0.009078 / 0.009079, outside 0.005778 / 0.005778, hoop 166.34 / 166.67 |
| kirsch-plate | pass | Kt 3.017 / 3, side −1.019 / −1 |
| nafems-le1 | pass | σyy at D 92.60 / 92.7 |
| nafems-le10 | fail | σyy at D −4.98 / −5.38 (7.5 % low): the 8 × 16 × 3 divisions cut into tetrahedra are too coarse through the thickness for the bending stress at the surface point D |
| nafems-le5 | pass | σxx at A −109.4 / −108 (the five blocks' shared nodes joined into one body) |
| scordelis-lo-roof-solid | pass | −0.2990 / −0.3024 |
| mh-straight-cantilever | fail | extension passes; in plane 0.1040 / 0.1081 and out of plane 0.4135 / 0.4321: one cell across the beam cut into six tetrahedra is about 4 % too stiff in bending; the twist is not measured |
| mh-curved-cantilever | fail | in plane 0.0789 / 0.0873 (0.90), out of plane 0.444 / 0.502 (0.88): six cells over 90° and one across in tetrahedra (FieldCraft's own hexahedra get 0.88 and 0.80 on this mesh) |
| tension-coupling | pass | the largest von Mises stress 10 / 10; the reference point's displacement not measured |
| pure-bending-coupling | pass | σxx at the top 15 / 15; the reference point's rotation not measured |
| tube-torsion-coupling | pass | the shear stress half way along 1077.4 / 1078.3 (the kinematic coupling taken as a distributing one); the reference point's rotation not measured |

A quantity read at a coupling's reference point is not measured: our
remote loads (a distributing coupling) have no reference node.

### Phases 2 and 3 (mitcad#3332)

| case | what it checks | status |
|---|---|---|
| cantilever-frequencies | a clamped 20 × 1 × 1 bar's first bending pair and second mode against Euler–Bernoulli | pass |
| free-beam-frequencies | the same bar free: six rigid-body modes at zero, the first free–free bending mode, the total mass | pass |
| nafems-fv32 | NAFEMS FV32, a tapered membrane's six lowest in-plane frequencies | pass |
| buckle-euler-cantilever | a clamped–free column pressed at its end, Euler with Engesser's shear correction | pass |
| buckle-euler-pinned | the pinned column as its half on a symmetry plane | pass |
| buckle-plate-square | a simply supported square plate in compression, Bryan's k = 4 | pass |
| tie-heat-series | two blocks of conductivities 10 and 40 on non-matching meshes, tied, held at 20 and 100: the interface at 84, the flux 640 | pass |
| radiation-plate | a plate heated on one face, radiating from the other to 293.15 K, to 0 K, and beside convection | pass |
| initial-temperature-beam | a heat transfer's linear temperature taken as the strain-free state; the beam brought to 20 bends without stress | pass |
| nafems-fv2 | not run: beams (phase 6) | unsupported |
| kirchhoff-slab-steel | not run: its library steel's conductivity follows the temperature, ours is one per body | unsupported |
| radiation-lumped-cube | not run: a transient heat transfer, ours is steady | unsupported |
| radiation-slab-lattice, thin-wall-series-conduction | not run: heat through a fluid on FieldCraft's lattice | unsupported |

## The coarse meshes' failures refined (mitcad#3330)

NAFEMS LE10 and the MacNeal–Harder cantilevers fail on their recipes'
coarse meshes (the table above). `status.json`'s `converged.refine` lists
for the cantilevers the factors their blocks' divisions are multiplied by,
coarsest first: the straight one 1, 2 and 4 in every direction; the curved
one 1, 2 and 5. LE10, refined 1, 2 and 3 times in the plate's plane, came
within 3 % too (bundle checks of December 2026; refining through the
thickness alone made σyy at D worse, 8.23 % off against 7.52 %: the hole's
edge needs the in-plane resolution); its 20,736 elements took most of the
test's time, so a check runs it on its own mesh only.
`fieldcraft_cases_converge_as_the_mesh_is_refined`
(`tests/mesher/verification.rs`) runs each mesh (the iterative solver when
the direct one would not fit) and asserts mitcad#1335's criterion 1 on the
finest: every displacement within 1 % and every stress within 3 % of its
reference, every quantity's error smaller there than on the coarsest mesh,
and a quantity of each case measured on every mesh. It prints the table of
every mesh.

The curved cantilever is measured against the solid's own converged value
(`converged.against`: `own`), extrapolated from its three meshes
(Richardson): MacNeal–Harder's values are a thin curved beam's theory,
which a solid does not converge to. Refined, its in-plane displacement rises
past the reference (0.0789, 0.08740, 0.08836 against 0.08734; a
displacement-based solution approaches its limit from below, so the solid's
value lies at least 1.2 % above), and its out-of-plane one settles near
0.493, about 1.8 % below 0.5022 (the clamped root holds the cross-section's
warping, which stiffens the twist). The table shows the extrapolated value
and how far the reference lies from it.


## The cases not run here, by what they need

- **Other analyses (their phases of mitcad#1335):** heat:
  stefan-two-phase (a transient freezing front in a fluid on FieldCraft's
  lattice; ours is steady conduction in solids), nafems-le11 (no recipe in
  FieldCraft yet); thermal expansion past yield or at finite strain
  (phase 5): nl-thermal-expansion, j2-heated-bar; contact and
  friction (phase 4): nl-contact-patch*,
  nl-hertz-cylinder*, nl-friction-sliding-blocks,
  nl-cattaneo-mindlin-cylinder, explicit-contact-patch; nonlinear
  material and geometry (phase 5): arc-shallow-arch, j2-bauschinger,
  j2-uniaxial-explicit, nl-j2-*, nl-mooney-rivlin-*, nl-neo-hookean-uniaxial,
  nl-yeoh-uniaxial, nl-hybrid-incompressible, nl-cook-membrane,
  nl-cylinder-inflation, nl-elastica-cantilever*, nl-patch-hex8*,
  nl-rigid-rotation, plastic-hinge-cantilever, plastic-thick-cylinder;
  beams and shells (phase 6): general-profile-cantilever, nafems-le2,
  nafems-le3, nafems-le6, pinched-cylinder, pinched-hemisphere,
  scordelis-lo-roof-shell, pipe-closed-pressure, pipe-pressure-loop.
- **Bonded contacts:** tie-patch measures the stresses of elements by
  FieldCraft's numbers (our tetrahedra are numbered otherwise), and our
  node-to-surface tie does not pass a patch test on non-matching meshes
  (`core/fea/README.md`, "Contacts"); its heat counterpart,
  tie-heat-series, is run.
- **Two-dimensional and axisymmetric elements (none in MitCad):**
  kirsch-plate-plane-stress, lame-cylinder-plane-strain,
  lame-cylinder-axisymmetric, nafems-le1-plane-stress, nafems-le7,
  rotating-cylinder-axisymmetric, rotating-disc-plane-stress,
  shaft-torsion-axisymmetric, shaft-torsion-hollow-axisymmetric.
- **Elements given node by node that are not quadratic tetrahedra:**
  patch-hex8, patch-hex8-incompatible, patch-hex20, patch-hex20-reduced,
  patch-tet4, patch-wedge6, mh-solid-patch, mh-twisted-beam.
- **Several materials in blocks sharing nodes** (our bodies share no
  nodes): mh-thick-cylinder.
- **Other loads and states:** initial-stress-beam (an initial stress),
  lame-cylinder-linearisation (stress linearisation through a wall).
- **Geometry made by SolidCraft** (`design.json`): filleted-bracket-fillet-stress,
  filleted-bracket-fillet-stress-coarse, octree-filleted-bracket; the
  same parts meshed by our mesher come with the corpus checks.
- **The mesher's own cases** (cdt-cylinder, cdt-stepped-block): FieldCraft's
  tests of its mesher, which `core/tetmesh/tests/mesher/mesh_bodies.rs` covers for
  our use of it.
- **Explicit dynamics and fluids** (not in mitcad#1335's scope):
  bar-pressure-wave, bar-rigid-wall-impact, explicit-*, taylor-bar,
  characteristic-outlet-reflection, conjugate-cavity-centred-body,
  cylinder-channel-2d1, dam-break-martin-moyce, de-vahl-davis-*,
  free-surface-*, frozen-channel-poiseuille,
  heated-square-cylinder-channel, lid-driven-cavity-re100,
  pipe-poiseuille-interpolated-walls, power-law-poiseuille-*.
- **The same as a case run here in another element:**
  cantilever-hex8-incompatible and cantilever-hex20 (cantilever-tet10's
  beam; hexahedra are cut into the same tetrahedra here).
