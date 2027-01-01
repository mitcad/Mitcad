# mitcad-fea

MitCad's own finite element solver for solid bodies (mitcad#1335, the
simulation specification). No OCCT, no kernel and no model types: a mesh
comes in as plain data, supports and loads select its tagged faces, edges
and vertices, and the results come out per node and element. The mesher
(`core/tetmesh`, mitcad#2630) makes the meshes of the studies in the model,
which use this crate; its own tests build their meshes themselves.

Its textbooks are Zienkiewicz, Taylor and Zhu, "The Finite
Element Method" (the tet10 element), Bathe, "Finite Element Procedures"
(the Sturm sequence check), Golub and Van Loan, "Matrix Computations"
(Jacobi's eigenvalue method). The direct solver's sparse factorisation is
a library, called and not copied: faer (MIT, named as usable in
mitcad#1335 section 3; mitcad#3331).

## What it does (phase 1, the solver core)

- **Element:** the quadratic tetrahedron (tet10), corners positively
  oriented, mid-edge nodes in the order of `mesh::TET10_EDGES`; full
  integration with four points (exact for straight-sided elements); curved
  elements by their mid nodes. A mesh whose element has a Jacobian that is
  not positive at an integration point or node is refused, naming the
  element.
- **Material:** isotropic linear elastic (Young's modulus, Poisson's
  ratio), density for gravity, yield strength for the safety factor. A
  missing value is refused in words ("Young's modulus not given for
  Steel"), never taken as 0.
- **Supports** (`SupportKind`): fixed; prescribed displacement components
  along the axes of any orthonormal coordinate system; frictionless (the
  normal of the faces held, one direction per face at shared nodes); pin
  in a cylindrical face (radial, tangential and axial each held or free).
  Every support is a set of conditions `d · u = value` per node; a node's
  directions are made orthonormal and completed to a node basis, the
  system is assembled in the node bases and the prescribed components are
  eliminated: supports in any direction are exact (no penalty). Supports
  that contradict each other at a node are refused, naming both.
- **Loads** (`LoadKind`), as consistent nodal forces: a total force over
  faces (by area), edges (by length) or vertices (equally); pressure
  normal to faces; a moment about an axis spread over faces; gravity; a
  remote force and moment carried onto faces by a distributing coupling
  (a traction uniform for the force and linear about the faces' centroid
  for the moment, with the same resultant); a bearing load on a
  cylindrical face (cosine distribution over the loaded half; on a part of
  a bore the cosine is about the direction in which a freely sliding shaft
  gives way, so that nothing pushes across the force); rotation
  and loads along blades and wings
  ([below](#rotation-and-loads-along-blades-and-wings-mitcad6074)).
- **Load cases:** loads with factors; one factorisation solves every case.
- **Pre-check** (`precheck`): the mesh, every body's material, every
  support and load selecting something, and every body held against
  rigid-body motion, the free motions named: "body Block can move along Y,
  move along Z and rotate about X" (the null space of the supports'
  conditions on the six rigid motions). A frictionless round face
  (`quadric.rs`: a cylinder, a cone, a sphere through the face's nodes) has the
  surface's own normals, so that a round part free to turn is named, not held
  by the elements' normals, 0.02° to 0.2° off.
- **Solvers** behind one interface (`solver::prepare`), chosen by memory:
  direct (faer's sparse LDLᵀ after an approximate minimum degree
  ordering, mitcad#3331) when its factor fits in
  `SolverSettings::memory_limit`, iterative (conjugate gradients with the
  algebraic multigrid preconditioner, below) otherwise; either can be
  forced. The direct solver's size comes from its symbolic analysis
  (`solver::SymbolicLdlt`: the ordering and the factor's pattern, made
  before any number of the factor): the factor's entries, its structure,
  the lower triangle handed to it and the workspaces of the factorisation
  and of a solve (`factor_memory`). A model that fits neither is refused
  with its size and the memory it needs. The default limit (1 GiB) is a
  placeholder: the application passes what fits in its free memory.
- **Cancel and progress** (`Control`): every long loop checks the cancel
  flag (each iteration and a few elements; the direct solver before and
  after its factorisation and each solve, as faer's factorisation runs to
  its end once started); progress by
  stage (check, assembly, factorisation, solve, recovery; a study's
  solve reports its meshing as the stage before them, `Stage::Mesh`).
  An analysis that runs the linear solver inside a loop of its own (the
  nonlinear one's increments, the contacts' steps, a conduction with
  radiation) tells that loop beside the stage (`Control::with_loops`,
  `LoopProgress`: the step, the load factor reached, the iteration, the
  halvings, how each increment ended; mitcad#6789), and the linear solver's
  runs in it report no stages.
- **Kept steps while it is solved** (`kept_steps`, mitcad#6969): the
  nonlinear analysis hands each load step it keeps to a `StepKeeper`
  (`Control::with_steps`) with what is known of the solve so far
  (`SolvedSoFar`), and takes the steps back at its end, so that each is in
  memory once. Without one it keeps them itself; the numbers are the same.
- **Results** (`StaticResult`): displacements; strain and stress at every
  element's ten nodes (`element::nodal_values`: taken there in a straight or
  well-shaped element; in a curved one whose Jacobian falls below 0.6 of its
  straight-sided shape's somewhere, at its four integration points and
  carried linearly to the nodes, as the strain taken at a node grows without
  bound where the Jacobian goes to 0, mitcad#6764; the modes', the mixed
  models' and the heat flux likewise, the nonlinear analysis' always from the
  integration points), unaveraged, and averaged per node (bodies share no
  nodes and a body has one material, so no average crosses a body or a
  material boundary); von Mises, principal values and directions, Tresca
  (`SymTensor`); the reaction force of each support and its moment about
  the origin; the largest displacement and von Mises stress; the lowest
  safety factor.
- **Results file** (`store`): the mesh, the bodies' names and every load
  case's results as one binary file under the key of their inputs, for the
  model's results cache, and (version 2, mitcad#2630) the mesh's checks as
  the model wrote them; a damaged, cut or other version's file is refused
  in words.
- **Probes** (`probe`): the element a point lies in (Newton's method on
  the element's map; a point a little outside a curved face's facets is
  taken in the nearest element) and the results there: stresses, strains,
  plastic strains and heat fluxes between the averages at the element's
  nodes, which the colors show, or between the element's own values there
  (`read_at`); and all of one element's nodes at once (`values_at_nodes`).
- **VTK file** (`vtk`): the mesh and one load case as a `.vtu` file
  (quadratic tetrahedra, cell type 24; displacement, von Mises, stress and
  strain at the nodes, the body per cell; the units in a comment).

Units are the caller's, consistent: for millimetres, newtons, megapascals
and tonnes per cubic millimetre (gravity 9806.65 mm/s²).

## Phase 2: modal analysis and linear buckling (mitcad#3276)

Written from Bathe, "Finite Element Procedures" (the geometric stiffness,
section 6.2; the Sturm sequence check, section 11.4.3), Golub and Van
Loan (block Lanczos, Householder tridiagonalisation and the implicit QL
method), Ericsson and Ruhe (the spectral transformation), Wu and Simon
(thick restarts), Walkington (the 14-point rule).

- **Element matrices** (`dynamics`): the tet10's consistent mass
  `∫ ρ N_a N_b dV` and geometric stiffness `∫ ∇N_a · σ ∇N_b dV` of a
  solved static state, with a positive 14-point rule of degree 5 (exact
  for straight-sided elements).
- **Pressures that turn** (`pressure_stiffness`): a pressure stays square
  to its wall, so the load case's pressures (a liquid's too) add their own
  stiffness, `∫ p N_a (x_s × u_t − x_t × u_s) ds dt` made symmetric, to
  `K_G` in buckling and in a prestress. Without it a long tube under outside
  pressure would buckle at `4 E'I/R³` instead of `3 E'I/R³` (H. E. Williams,
  JPL Technical Report 32-1421, 1970). Left out: the edge part of a pressed
  area with a free edge, which is not symmetric. A flat area pressed on its
  own (a column's end) has the potential of the volume it sweeps along its
  normal instead, `∫ p (δw div u + w div δu) dA` with `w = u · n`: the same
  where its edges are held, and at a free end the force keeps its direction,
  as Euler's column has it. A curved area with a free edge, a rounded column
  end pressed alone, has no such potential here and its multipliers are not
  to be trusted; give it a force.
- **Eigensolver** (`eigen`): block Lanczos with full
  reorthogonalisation in the B inner product and thick restarts, on a
  shift-inverted operator `A⁻¹ C`; the block finds multiple eigenvalues
  (a square beam's two bending modes, a free body's six rigid motions).
  The direct solver also factorises indefinite matrices without pivoting
  (`SparseLdlt::factor_indefinite`) and counts their negative pivots,
  the number of eigenvalues below the shift (by Sylvester's law of
  inertia, whatever the ordering). An analysis makes one symbolic
  analysis and factorises every shifted matrix with it (they share the
  stiffness' pattern); its memory estimate counts two factors (the
  shift-invert one stays while the Sturm check factorises another; one for
  a range, whose modes are counted first and checked then) or, when it is
  more, every mode's strain and stress (960 bytes an element).
- **Modal analysis** (`modal::solve_modal`): `K φ = ω² M φ`, the N lowest
  modes (verified by the Sturm check: when it counts more below the last
  one found, more are asked for) or every mode in a frequency range (the
  count from two Sturm checks, the shift in the range's middle). Free
  bodies are allowed (the shift then a little below 0); a mode whose
  mass-norm lies in its bodies' rigid motions is marked rigid when it is
  among the lowest as many as the motions nothing holds (a block that
  bounces on an elastic support is not). An optional
  prestress adds the geometric stiffness of a load case's static state.
  Participation factors and effective masses along and about the axes
  through the centre of mass.
- **Linear buckling** (`modal::solve_buckling`): `(K + λ K_G) φ = 0` as
  `K⁻¹ K_G φ = μ φ`, `μ = −1/λ`, self-adjoint in K's inner product; the
  multipliers smallest in size, counted by the negative pivots of
  `K ± Λ K_G`; negative ones (the load reversed) marked. When every one
  asked for is negative (members in tension have them), the lowest positive
  one up to 100 (`BUCKLING_SEARCH`) is looked for on its own, bracketed by
  the pivots of `K + Λ K_G` and computed by `(K + σ K_G)⁻¹ K`, and added;
  `EigenSummary::only_reversed` says that there is none.
- **Bonded contacts** tie their bodies through `Cᵀ K C`, `Cᵀ M C` and
  `Cᵀ K_G C`, as the static analysis does; bodies bonded together are one
  rigid whole (`rigid::first_joined`) in the check, the Lanczos block and
  the rigid modes' measure. Other contacts are refused.
- **Results:** each mode a case of a `StaticSolution` (`Mode 1`, ...): its
  shape scaled to a largest displacement of 1, its strains and stresses;
  the values in `EigenSummary`, kept by the results file (version 3).
- Both need the direct solver and refuse in words: no density, a forced
  iterative solver, a load case that loads nothing, a prestress at the
  buckling load, a free body in a buckling study, too many modes.

`tests/solver/eigen_analysis.rs`: a cantilever's two lowest bending pairs
(Euler–Bernoulli) within 1 % on the finest mesh and closer than on a coarse
one, the first pair's effective mass (61.3 %); Euler's column pressed on its
free end, a bar's reversed multipliers before a strut's own, a tube under
outside pressure (`3 E'I/R³`, within 1.5 %); a frequency range against
the lowest modes, the prestress raising and lowering the frequency and
refused past buckling, two bodies bonded end to end against the whole beam:
free, with six rigid modes, and buckling.

## Phase 3: steady-state heat and thermal stress (mitcad#3277)

- **Heat conduction** (`thermal`, `solve_thermal`): `∇·(k ∇T) + q = 0`
  on the same tet10 mesh, one temperature per node, the conductivity per
  body (`ThermalMaterial`, refused in words when not given). Conditions
  (`ThermalKind`): a fixed temperature on faces, edges or vertices
  (eliminated like a support; two that hold the same node at different
  temperatures are refused, naming both), a heat flux into faces, heat
  generation in bodies, convection `h (T − T∞)` and radiation
  `ε σ (T⁴ − T∞⁴)` in absolute temperatures, the latter solved by Newton's
  method (the boundary term's tangent, to a change below 1e-10 of the
  largest absolute temperature, at most 50 iterations). A body with no
  fixed temperature, convection or radiation is refused (its temperature
  is not determined). The same linear solvers as the static analysis.
  Results (`ThermalSolution`): the temperature of every node, the heat
  flux `−k ∇T` at each element's nodes (averaged per body by
  `nodal_flux`), and the heat through each condition into the bodies (a
  fixed temperature's from the balance at its nodes; they sum to zero).
  The units with millimetres: mW, mW/(mm·K) (numerically W/(m·K)),
  mW/mm², mW/(mm²·K), mW/mm³ and `STEFAN_BOLTZMANN` in mW/(mm²·K⁴);
  temperatures in °C (`ThermalProblem::absolute_zero`).
- **Thermal stress** (`solve_static_with_temperature`, `ThermalStrain`):
  the thermal strain `α (T − T_ref)` of every node's temperature as
  consistent nodal forces `∫ (3λ + 2μ) α ΔT ∇Na dV` added to every load
  case; stresses from the elastic strain (total less thermal), strains
  reported total, reactions balancing the thermal forces too.
- **Results file** version 3: the heat conduction's results after the
  load cases. The surface field (`thermal_surface_field`, temperature or
  heat flux), probes (`thermal_values_at`) and the VTK file
  (`vtk::thermal_vtu`) show them.
- **Bonded contacts conduct** (mitcad#3332, section 9;
  `ThermalProblem::contacts`): a perfect contact ties the slave side's
  temperatures to the master side's (`contacts::tie_held`, a node of a
  fixed temperature staying its own), so bodies bonded on matching meshes
  conduct as one; a contact with a `Contact::conductance` `h` passes
  `h (T_s − T_m)` per area, integrated over the mortar segments (each
  slave triangle clipped by the master triangles, `contacts::surface_pairs`,
  `mortar::segment_points`), exact on flat faces whether the meshes match
  or not: the resistance `1/h` in series. A body
  bonded to one whose temperature is determined needs no condition of its
  own; the heat a fixed temperature takes in includes what tied nodes pass
  to it. The structural analyses do not read the conductance. A
  convection or a radiation acts on what the bonded contacts leave of its
  faces, on both sides (`outside`: the face's integral less the covered
  segments').
- **Over time** (mitcad#6152, `transient`, `solve_transient`):
  `ρ c ∂T/∂t = ∇·(k ∇T) + q` from a starting temperature per node to an end
  time, on the same conduction matrices, conditions and contacts, each
  condition with an optional `TimeTable` of factors. The heat capacity is
  lumped by the consistent matrix' diagonal (every node's positive); the
  warming that heat fluxes and heat generation drive is solved beside it with
  the consistent capacity, and what the lumped one misses of it is added as a
  load, so an insulated body making heat warms evenly on every mesh. The
  scheme is Alexander's two-stage, second-order, L-stable diagonally implicit
  Runge–Kutta method: one matrix for both stages, so a fixed step factorises
  once per stretch of constant conditions; the automatic step halves and
  doubles by the difference to the first-order result. No temperature leaves
  the range of the conditions and the start: a node past it gives the heat it
  has too much of to the nearest nodes with room (the repair of Liska and
  Shashkov), and a step so long that a whole body would pass its surroundings
  is taken with the backward Euler method. Results (`TransientResults`, in
  `ThermalSolution::transient`): the temperatures at up to 200 kept times, the
  extremes of the whole time, the heat stored and brought in, `solution_at` a
  time, `time_to_reach` a temperature, a point's `history`. A cancelled run
  keeps its steps. Results file version 14.
- Radiation may go to surroundings at absolute zero; Newton's method
  starts at least at the lumped temperature at which the radiating faces
  give off the heat the fluxes and the generation bring in (mitcad#3332).

`tests/thermal` (one test binary): a wall with convection (exact on every mesh,
both solvers, the heat balance), a quarter tube generating heat with an
insulated bore against `T(r) = Ts + q (b² − r²) / 4k − q a² ln(b/r) / 2k` (the
error falling with refinement, below 1 % of the rise on the finest mesh), a wall
radiating against the surface temperature where conduction meets radiation, the
refusals, the results file, field, probe and VTK file; the temperatures of a
heat conduction linear along a free bar held at one corner and on two planes, so
that its cross-sections bend freely (no stress), and heat combined with a pull;
heat through bonded contacts (`contacts.rs`, mitcad#3332: two materials in
series, on matching and non-matching meshes with both solvers, a contact
conductance's series resistance and jump, a body determined through its
contact). The solid cylinder generating heat on generated meshes and the
modal, buckling and heat verification cases are `core/tetmesh`'s tests.

## Not yet here

Brought up to date by mitcad#6634. Every phase of mitcad#1335 is here and
released since 0.96.0: the solver core with bonded contacts, the error
estimate, mesh convergence, the multigrid and the sparse direct solver
(phase 1, below), modal analysis and buckling (phase 2), heat and thermal
stress (phase 3), contacts that open and slide with bolt preload (phase
4), large displacements and plasticity (phase 5), beams, shells and mixed
models (phase 6), topology optimisation with its stress constraint (phase
7) and the GPU backend (phase 8), each in its section below. The Simulate
workspace, the studies in the model, their commands, the results cache, the
report and `mitcad-cli simulate` use this crate (`core/model/src/simulation`,
`reference/simulation.md`, "Simulation studies"), on meshes the analysis mesher makes
(`core/tetmesh`, mitcad#2630). Its reference tests run
verification cases (static, modal, buckling, heat) on this solver
(`core/tetmesh/tests/fieldcraft-cases`). The GPU was compared with the CPU on
a Vulkan adapter (mitcad#5694; the check is `core.fea_gpu`).

What is still to come is measured, not written: the reference meshes' data
with the finite element results on them (criterion 2, mitcad#4811; the tools
are in `tools/mesher-reference/`, mitcad#5180), and the speed limits timed on
the reference machine (criterion 3, the ignored tests of
`core/model/src/simulation/speed_tests.rs`).

## Tests

`core.fea` (`tests/solver/static_analysis.rs`): structured tet10 meshes of a
block and of a thick tube built in the test (`tests/solver/support`), the
constant-stress patch on distorted elements (exact stress and
displacement, both solvers), a prescribed displacement in a rotated frame,
a cantilever against Timoshenko's beam theory within 1 % and its error
falling with refinement, Lamé's thick tube (radial displacement within 1 %,
hoop stress within 3 % at the bore), the reactions balancing face, edge,
vertex, gravity, remote and bearing loads, load cases by superposition,
the pin support, the direct and iterative solvers agreeing, and the
pre-check's messages (free motions, conflicting supports
by the names of those that conflict), cancellation and the memory limit.

`tests/solver/results_io.rs`: the results file read back the same and damaged,
cut, other-version and longer files refused; a probe inside the mesh
(exact displacement, stress and strain of a uniform tension) and one
outside.

## Contacts (mitcad#3283)

`contacts`: finding the faces of different bodies that touch and bonding
them (mitcad#1335 section 7.4).

- **Detection** (`contacts::detect`) on triangulated faces (the mesh's
  boundary, `contacts::mesh_surfaces`, or a body's tessellation): a face
  touches a face of another body where sample points inside its triangles
  lie within the tolerance of the other's triangles, straight across (the
  offset along the other's normal, not beside its border) with the normals
  facing each other; each pair comes with the area found touching. Faces
  meeting only along an edge or at a point are no contact.
- **Bonded contacts** (`Contact`, `ContactKind::Bonded`, in
  `StaticProblem::contacts`): the finer side (the slave) is tied to the
  other by a mortar tie (`mortar`, mitcad#3330, below): every slave node
  whose faces the master side covers follows a sparse combination of
  master nodes. The constraints are eliminated
  (`contacts::tie`, the assembly through `Cᵀ K C` for the elements that
  touch a tied node): the system stays symmetric positive definite for
  both solvers, the constraints hold exactly, and no penalty spoils the
  conditioning. Matching meshes act as one body, and a uniform stress
  passes non-matching meshes exactly (the patch test).
  `contacts::tie_points` gives each slave node's projection on the
  master's six-node triangles (the master nodes, their weights, the gap
  and the master's normal), for phase 4's separating and friction
  contacts (mitcad#3278).
  A slave node a support holds in every direction stays the support's;
  one held in some directions follows its master in the others; a master
  node tied elsewhere is replaced by what it is tied to. Loads on tied
  nodes go to their masters; reactions at held master nodes include what
  their tied nodes pass on.
- **Pre-check:** bodies joined by contacts are checked against rigid
  motion as one group (`rigid::check_joined`); a free group is named by
  its first body with the bodies bonded to it.

Tests: `tests/analysis/bonded.rs` (the touching faces found, not edges;
a bar in tension exact on matching and non-matching meshes
with both solvers, its second body held through its contact; a finer side
covered in part; a contact that does not touch refused).

## The mortar tie (mitcad#3330)

`mortar` (written from Wohlmuth 2000, Popp, Wohlmuth, Gee and Wall 2012
and Puso 2004): `∫ ψ_j (u_s − u_m) dΓ = 0` for every slave node `j`.

- **Slave basis:** each six-node slave triangle's shape functions changed
  to `N̂_c = N_c + α (N_m1 + N_m2)` at a corner, `N̂_m = (1 − 2α) N_m` at a
  mid node (α = 1/5): the same space, each function integrating to a
  positive value (a corner's own integrates to zero).
- **Dual basis:** `ψ = A N̂` per triangle, `A = D_e M_e⁻¹`, biorthogonal
  to `N̂` and summing to 1, so the slave side's matrix `D` is diagonal and
  constant tractions lie in the multipliers' space.
- **Segments:** each master triangle facing a slave triangle within the
  reach is projected into its plane and clipped by it (Sutherland–Hodgman);
  a seven-point rule of degree five on the pieces' fans integrates
  `M_jl = ∫ ψ_j N_l` and `D_j = ∫ ψ_j` exactly for flat triangles.
- **Elimination:** `û_j = Σ_l (M_jl / D_j) u_l` for each slave node whose
  faces the master side covers at least half way (the weights sum to 1),
  the nodal values through the transformation, `u_m = (1 − 2α) û_m +
  α (û_c1 + û_c2)` at a mid node. Nodes a support holds in every direction
  or another contact tied stay as they are.

The patch test passes: a linear displacement field satisfies the
constraints, and the jump's work against a constant traction vanishes for
every admissible displacement.

## Multigrid, error estimate and mesh convergence (mitcad#3283)

- **Algebraic multigrid** (`amg`): the iterative solver's preconditioner
  is one V-cycle of our own smoothed aggregation (Vaněk, Mandel and
  Brezina, 1996), replacing the diagonal one: the six rigid-body motions of
  each node in its basis as the near-null space (`analysis` builds them,
  `solver::prepare_with`; without them the constant vector), aggregates of
  strongly connected nodes (θ = 0.08), the tentative prolongator from the
  near-null space orthonormalised per aggregate, smoothed by one damped
  Jacobi step (`ω = 4/(3ρ(D⁻¹A))`), Gauss–Seidel over the nodes, forward
  before and backward after the coarse correction (a symmetric
  preconditioner; color after color, see "A large study on several cores"),
  and a dense factor on the coarsest level (at most 800 rows; sweeps when
  coarsening stalls above 3000). The memory estimate that chooses between
  the solvers counts the hierarchy.
- **Error estimate** (`estimate`): Zienkiewicz–Zhu (1987): the stresses
  averaged at the nodes (per body) against each element's own, in the
  energy norm per element and as the relative error;
  `estimate::refined_sizes` gives the element sizes a new mesh needs for a
  target error (quadratic elements: `h (η_allowed/η_e)^½`, only where the
  error is above the allowed share).
- **Mesh convergence** (`convergence::converge`): solve, refine everywhere
  (`Refinement::Global`, each size × 0.7) or where the error is large
  (`Refinement::Local`, halving the error each step), solve again until
  the watched value (`Watched::MaxVonMises`, `MaxDisplacement`, a `Probe`)
  changes less than the tolerance (2 %) or the solves run out (5); the
  meshing is the caller's (`Refine`: the size each element of the last
  mesh should have; `size_points` gives them as points with sizes for a
  mesher's local size field). Every load case is watched, and with
  `Global` a stress counts as settled only when the elements round it did
  become smaller, by at least the root of the factor
  (`ConvergenceStep::refined`). The history (`ConvergenceStep`: nodes,
  elements, equations, the value, its change, the estimated error) of the
  case that changed most (`case`), a peak that keeps rising
  (`Convergence::rising`: a singularity), about how much more the value
  would change on finer meshes (`left`, Richardson's extrapolation) and why
  no finer mesh could be made or solved (`stopped`) come back with the last
  solve. `converge_model` does the same for bodies expanded by their
  temperatures (thermal stress), solved again on each mesh.

Tests: `tests/analysis` (`multigrid`: a Poisson system in few iterations,
iterations that hardly grow with a cantilever's mesh, a bent plate as the direct
solver solves it; `convergence`: the error falling as a cantilever's mesh is
refined, local refinement where the error is large, the driver refining until
every load case settles, the bent one within 1 % of beam theory, never on a mesh
that stayed as it was; `thermal/thermal_stress`: a heated plate refined until
its stress settles).

## Nonlinear analysis: large displacements and plasticity (mitcad#3279)

Phase 5 (mitcad#1335 section 11), `solve_nonlinear` in `nonlinear`, the
material in `plasticity`:

- **Large displacements** (`NonlinearSettings::large_displacements`): the
  total Lagrangian formulation on the tet10 element (Bathe, "Finite
  Element Procedures", section 6.2.3; Belytschko, Liu and Moran,
  "Nonlinear Finite Elements for Continua and Structures", chapter 4): the
  deformation gradient `F = I + ∇₀u` at the four integration points of the
  undeformed element, the Green–Lagrange strain `E = ½(FᵀF − I)`, the
  second Piola–Kirchhoff stress `S` (of the material law on the logarithmic
  strain, below), the internal forces `∫ Bᵀ S dV₀` with
  `B = sym(Fᵀ∇N)`, and the tangent's material part `∫ Bᵀ D B dV₀` and its
  initial-stress part `∫ ∇Naᵀ S ∇Nb dV₀ I`. Without large displacements
  `F` is the identity in `B` and `E` the small strain: the same code is the
  linear element (a test checks it against `solve_static`).
- **Follower pressure:** with large displacements a pressure acts as
  `−p n` on the deformed faces (their normal and area at the current
  displacement, `follower_pressure_forces`); forces, gravity and the
  centrifugal force are dead.
  The pressure's own stiffness, made symmetric (`pressure_stiffness.rs`; it
  is so by itself where the pressed area's edges are held or end at a
  symmetry plane), is in the tangent with rubber or contacts that open, whose
  solver takes a tangent that is not positive definite (mitcad#7034).
  Elsewhere it is left out; where pressures turn far those iterations
  converge linearly instead of quadratically.
- **Moments and loads at a point** (`carried.rs`): with large
  displacements a Moment, a Remote load and the pull on a point mass are
  put on the displaced faces at every iteration, so a moment keeps its size
  and its axis, and a remote point goes with its faces as on a rigid arm
  (the rotation that fits the faces best, Horn 1987). Their own stiffness,
  `B D Bᵀ` of rank three for each load, is in the tangent (Woodbury's
  formula) and in the test of a collapse, so a post with its load on an arm
  stops at its own buckling load. The tangent's factor itself is without
  it: a bar as stiff sideways as up and down bent by a moment past about
  80° may stop there although it could carry on; a flat strip does not.
- **Pins:** with large displacements the nodes of a Pin that holds
  radially and lets the part turn stay on their circle about its axis:
  their free component is the arc, their directions are those of the place
  they have reached, renewed at every iteration, and the tangent has the
  circle's part (the pin's push over the radius). A node that another
  support holds across the axis or a contact ties keeps its directions, as
  every other support does (a frictionless support on a curved face too).
  Forces that end as rounding, of a part that only turns, are measured
  against the largest ones met on the way (1e-6 of them).
- **Plasticity** (`Hardening`): von Mises (J2) plasticity with isotropic
  hardening, the strain split additively into elastic and plastic parts:
  the small strain, or with large displacements the logarithmic strain
  `½ ln(1 + 2E)` (`log_strain.rs`; Miehe, Apel and Lambrecht 2002: the
  radial return stays that of small strains, its stress and tangent are
  pulled back to `S` and `∂S/∂E` by the divided differences of the
  logarithm in the principal axes). So a curve of true stresses is read as
  it is, and a pulled part has its limit load. Elastic bodies follow the
  same law (Hencky's), which stays stiff in compression. Bilinear hardening (`yield_strength`,
  `tangent_modulus` `Et`: the hardening modulus over the plastic strain is
  `H = E Et / (E − Et)`) or a uniaxial stress–strain curve of (total
  strain, stress) points from the yield point on, turned into a yield
  stress over the equivalent plastic strain (`ε − σ/E`), piecewise linear,
  constant past its last point; a falling curve is refused (softening
  makes the result depend on the mesh). Radial return mapping (Simo and
  Hughes, "Computational Inelasticity", section 3.3), the increment of the
  equivalent plastic strain found exactly segment by segment of the
  piecewise linear curve, and its consistent tangent (de Souza Neto, Perić
  and Owen, "Computational Methods for Plasticity", equation 7.120), so
  Newton's iterations converge quadratically. The state of each
  integration point (plastic strain, equivalent plastic strain) is kept
  per converged increment.
- **Load steps:** the load case's loads and the supports' prescribed
  displacements rise from nothing to their full values in `steps` equal
  steps. Each increment is solved by Newton–Raphson: the predictor from
  the converged state with the prescribed components' increment on the
  right-hand side (`−K_fp Δu_p`), then corrections until the residual (the
  out-of-balance forces on the free equations over the larger of the
  external forces and the internal ones, reactions included) is below
  `tolerance` (default 1e-6). An increment fails when it does not
  converge in `max_iterations`, its residual grows past 1e10, an element
  turns inside out (`det F ≤ 0`) or the linear solver meets a singular or
  not converging system; it is then halved (at most `max_bisections`
  times; two easy increments double it back). Bonded contacts tie their
  nodes as in the linear analysis.
- **Line search** (mitcad#6794): a Newton step is measured by the work the
  out-of-balance forces do along it, `g(s) = r(x + s Δx) · Δx`, the slope
  of the elastoplastic body's incremental potential. `g(0) < 0`: the forces
  push along the step. When they push back at its end with more than half of
  that, or its end turns an element inside out, the step went too far, and a
  share `s` with `|g(s)| ≤ ½ |g(0)|` is taken: by straight lines between a
  place where they push along it and one where they push back, at most eight
  tries, each of the internal forces alone (no tangent, no factorisation).
  The first iteration, which moves the prescribed components, is taken
  whole, and so is every step that does not go too far: an elastic
  cantilever's iterations are the ones they were. Without it a body that
  hardens little did not converge past yield: the tangent of a section that
  has yielded through is a thousandth of the elastic one, so the step is
  long, and on its way points become elastic again and stop the body. Whole
  steps went back and forth past them, the residual staying at a tenth or
  more of the forces, until the tangent of a state that far off was no
  longer positive definite; the linear solver refused it, and the increment
  was halved. A state in balance that has no positive tangent (a limit load,
  a post that buckles) still ends the analysis as before.
- **The iterations of plastic bodies** (`nonlinear/yielding.rs`,
  mitcad#6954), in a study without rubber and without contacts that open or
  slide:
  - An increment starts where the last one was heading. The stiffness of a
    converged state is the elastic one, as nothing flows until the load moves
    on, and Newton's first correction with it goes far off once a section has
    yielded through.
  - A correction that goes too far is shortened by the line search above; the
    place it ends at is the next iteration's, not calculated again.
  - A stiffness is kept for the next correction (modified Newton) when at the
    rate the last one converged three more reach the tolerance.
  - The iterative solver solves a correction as exactly as its iteration can
    use (an inexact Newton method, Eisenstat and Walker 1996; mitcad#7338).
    What may be left of it is a tenth of the square of what the last correction
    left of the residual: a tenth at most, while a section yields through and a
    correction takes a tenth off the residual. Conjugate gradients stop when no
    more than that is left both of the linear residual and of the correction in
    the energy norm, which their last ten steps tell (`compute::Rough`): the
    residual alone does not tell a rough correction from a poor one, as a small
    force left on a yielded section is a large part of it. They stop at the
    same share of the residual alone from 1e-3 down, and at 1e-7 in any case;
    the GPU's go on to that. The increment still ends by the elements' own
    residual. The first correction of an increment that moves the supports, and
    one with loads that turn with their faces, are solved to 1e-7.
  - The reported lattice's first two load steps on its own 1 mm mesh (343 853
    unknowns, iterative on the CPU) took 706 s with the meshing when every
    correction was solved to 1e-7, in 38 iterations, and 396 s with 1e-3 as the
    widest residual, in 32: 33 s of meshing, 42 s of elements, 66 s to prepare
    29 stiffnesses and 251 s in 1870 iterations of conjugate gradients, some 58
    a correction. The energy came after that run. By hand:
    `tools/cli/simulation-nonlinear-whole-steps-reported-test.py --cli
    <mitcad-cli> --work <folder> --reported-mesh`.
  - A stiffness that is not positive definite is not used: the last one that
    was goes on, when the memory holds both, until the residual has halved;
    the increment fails when it does not. So no state is reached that would
    not stand on its own. The direct solver tells by its pivots. Conjugate
    gradients stopped early may not have met it, so once the residual is within
    `1e4` times the tolerance a stiffness must have solved one correction to
    1e-7 before it is kept.
  - An increment has all of its `max_iterations`: while a section yields
    through, the residual hardly falls for ten iterations and then falls at
    once (the reported lattice's first load step is at 0.75 after eight and
    converged after fifteen), so its rate does not tell whether it converges.
  - The size grows back after two increments with at most a third of
    `max_iterations` new stiffnesses. When an increment of the larger size
    fails, twice as many come before the next try (at most 16); one that
    converges sets it back to two. In the reported lattice (GitHub
    mitcad/Mitcad#1989) every third increment had been such a try, and failed.
  - The residual, its tolerance and the law are those of every study, so a
    step of the same size ends in the same state: `src/nonlinear_tests.rs`
    solves a pressed strut's load steps with these iterations and with whole
    Newton iterations, and the force, the largest stress, the largest plastic
    strain and the nodes' places agree within 1 % (mitcad#7147).
  - The reported lattice to its whole load on its own 1 mm mesh takes hours and
    is run by hand:
    `tools/cli/simulation-nonlinear-whole-steps-reported-test.py --steps 100
    --reported-mesh`, with `--before` to compare with another version's solve.
    Two versions are compared on one mesh only: the largest stress and plastic
    strain are those of one point, and two 1 mm meshes of the lattice gave
    0.116 and 0.078 with forces within 0.03 % of each other.
- **Results** (`NonlinearSolution`): a `StaticResult` per kept step (the
  end of each planned step, and the last converged state when it stopped
  early), named `Step 1`, …; the stresses are Cauchy stresses
  `F S Fᵀ / J`, the strains Green–Lagrange (or small), both and the
  equivalent plastic strain extrapolated from the integration points to
  the corners (the linear field through the four points) and averaged to
  the mid-edge nodes, and not brought back to the hardening curve there: in a
  perfectly plastic beam bent to five times its yield curvature the nodes read
  up to 18 % over the yield strength, the integration points have it exactly; reactions from the out-of-balance forces at the
  held nodes, their moments from the deformed places. The summary has
  each kept step's load factor, every increment tried with its residual
  per iteration (`Increment`, the convergence history) and `stopped`, the
  reason in words when the load could not be carried to its end (then the
  steps before are kept; with none, the solve is refused with it). The
  results file (`store`, format 4) keeps them.

Verification (mitcad#1335 section 16, criterion 5), `tests/nonlinear`:

- **A bar in tension past yield** (bilinear: 250 MPa, `Et` 2000 MPa, 1 %
  strain), held on three symmetry planes so the stress is uniaxial: every
  step's reaction, stress and equivalent plastic strain on the bilinear
  law within 1e-5, with small displacements and with large ones (the
  logarithmic strain, the reaction `s A₀ / l`); the uniform field is exact on any mesh, so its
  convergence test is two meshes and two step sizes giving the same
  values.
- **A cantilever with a large tip rotation** (length 50 depths, a dead
  tip force with `P L² / E I = 2`, the tip turned about 45°) against the
  elastica integrated in the test: every step's tip deflection within
  1 %, at the full load the deflection and rotation within 1 % and the
  shortening within 2 %; a coarser mesh is further off.
- **A largest force** with large displacements: a bar of
  `s = 500 ε^0.15` MPa stops at Considère's, 323.8 MPa on its first
  section.
- **An end moment** with `M L / E I = 1` against the circle it bends a bar
  to, the moment whole at the wall; **a post with its load on an arm** of
  half its length against `k L tan k L = L / a` (Timoshenko and Gere).
- **A ring turned by 5° on a pin** has no stress (with the first tangents
  kept it had more than 1000 MPa at the hole).
- The steps: a perfectly plastic bar pulled past its limit load stops at 80 %
  with its message; the results file.
- **A strut pressed far past yield** (`growing.rs`, mitcad#6954), leaning at
  45°, by 0.1 mm a load step along points of a reported curve, with six
  iterations at most: the first step is halved and the last ones are whole
  again. The iterations of a plastic body end where whole Newton iterations
  do (`src/nonlinear_tests.rs`, mitcad#7147): the same strut's force, stress,
  strain and places within 1 %.

### Rubber and contacts that slide far (mitcad#6434)

`solve_nonlinear_laws` takes each body's `Rubber` beside its hardening
(`rubber.rs`), and the problem's contacts that are not bonded when the
displacements are large (`sliding.rs`).

- **The laws** (`RubberLaw`): neo-Hookean, Mooney–Rivlin and Yeoh, of the
  invariants with the change of volume taken out, and `K/2 (J − 1)²`
  (Mooney 1940; Rivlin 1948; Yeoh 1993; Holzapfel, "Nonlinear Solid
  Mechanics", chapter 6).
- **The element**: the tet10 with one pressure per element, condensed out
  (Simo, Taylor and Pister 1985; the mean dilatation of Nagtegaal, Parks and
  Rice 1974). The system keeps its unknowns and its symmetry, and does not
  lock at Poisson's ratio 0.4995; the displacement element does. In the
  iterations the pressure is an unknown of its own (`Swelling`): a
  correction changes it by its own linear change of volume. Read from the
  deformed element instead, it answers the correction's square with the bulk
  modulus, 2000 times the shear stiffness, and good corrections look bad.
- **The constants** (`fit`): weighted linear least squares of a tensile
  test's nominal stress, with the largest deviation and the range; a law
  that would give way by itself is refused. `shore_a_modulus`: Gent's
  relation of 1958, 20 to 95 Shore A.
- **Contacts**: the points, the return map and the multipliers of phase 4
  (below), paired anew on the moved bodies in rounds until a fresh pairing
  leaves the step in balance. The softer side is the slave, a corner of it
  held by each face of the other side it lies on. The pressures are per
  undeformed area (Laursen 2002, chapter 5) and the friction's limits those
  of the last round's pressures, so that a round's equations are symmetric
  and an energy's; with deformed areas kept through a round the pressures
  would be dead loads as large as rubber's shear modulus, under which it
  gives way by itself. The results are per deformed area. A contact with
  the same faces on both sides is a body touching itself: each side carries
  half, the results give the whole. Most triangles near a point are then those
  beside it, on a lattice hundreds: one that cannot count (too far, or all of
  it turned the point's way) is left out before the nearest place on it is
  looked for, and the slave faces are looked at side by side
  (`sliding/other_side.rs`). A place that lay behind a triangle as drawn, in
  the body's own material, does not meet it. An overlap the
  bodies are drawn with is let go in proportion to the load; at the start only
  the contacts' forces
  act then, and they count among the forces the residual is measured by
  (mitcad#6897). A body may be held by its contacts alone: in the first round
  of a contact that has not pressed yet its points stick, as there is no
  pressure yet to take the friction's limit from (`limit_from`), and the next
  rounds let go those past their limit.
- **Until a body touches itself** (`Run::untouched`): when all the contacts are
  of a body with itself and nothing has pressed yet, an increment is solved
  without them first, a plastic body's with its own iterations
  (`yielding.rs`). It stands when no point presses where it ends, neither of
  the pairing it started with nor of a fresh one; else the rounds solve it from
  its start. One that fails without having touched is halved, and goes to the
  rounds only when it cannot be. Not for rubber, which meets itself early.
- **Rounds that swing** (`rounds.rs`, mitcad#7034): a round's pairing stands
  still while the bodies move, so the next one answers what the last one moved.
  Between bodies that yield easily (two thin arms that press each other) the
  answer can be larger than the change and point the other way: paired where the
  last round ended, the rounds move apart at any load step. Once a round moves
  the bodies back by more than half of what the last one moved them, the next is
  paired a share of the way, the multipliers too (Aitken's relaxation; Irons and
  Tuck 1969). A step still ends only when a fresh pairing of the bodies as they
  are leaves it in balance.
  `Control::with_rounds` tells every round with the corners that press and
  its iterations.
- **A gap follows both surfaces** within a round, to the second order of what
  they have moved since the pairing (`moving_gap.rs`, mitcad#7034): how the
  place met slides over the other face, how that face leans, and its curvature.
  With the places and the direction kept, two arms that lie on each other and
  lean together seem to come nearer by their thickness times the angle's
  square, and the pressure on them would gain work from it: a load along the
  pair that is not there, under which soft arms give way to the side. A fresh
  pairing starts without any movement, so the balance a step ends in is as it
  was.
- **The help for free bodies** (`help.rs`, mitcad#7034): a body its contacts
  leave free has a tangent that cannot be solved, so 1e-8 of the diagonal is
  added to it while there are contacts. Rubber's diagonal is that of its bulk
  modulus, and over a thin arm's nodes the help is about as stiff as the arm
  against bending: the corrections came out short by the same share each time.
  The helped tangent now only leads conjugate gradients on the bodies' own;
  along a direction in which they have no stiffness, or a negative one, the help
  stays.
- **Newton's iterations** with either: they start where the last step was
  heading, a correction that goes past the balance along it (the work the
  forces out of balance do changes its sign) is shortened to it, and the
  factorisation takes a tangent that is not positive definite, so only the
  direct solver is taken. The tangent has the stiffness of the pressures that
  turn with the walls: without it the bend's iterations fell by a fifth each at
  37 % of its load, slower the larger the load (mitcad#7034).
- **Rolling**: a round section between contacts without friction is free to
  roll, and on a mesh it rolls from corner to corner in jumps no step is
  small enough for. Such a study may stop on its way; its message says to
  give the contacts a friction, when the supports leave a body in a contact
  without friction free to turn (`may_roll`). A section held in its middle
  (symmetry) needs none.

Decided on the ticket: our own code of the same published methods on this
solver, not another crate beside it (one mesh, one material and one results
path).

Verification, `tests/nonlinear/rubber.rs` and `sliding.rs`: a bar at twice its
length for each law; a tube under inner pressure (Rivlin 1949); a strip glued
between plates (Gent and Lindley 1959) within 2 %, its two meshes within 1 %; an
O-ring's section squeezed by 5 % against Hertz's line contact within 2 %, and by
25 % held by its two plates' friction alone, its forces in balance
(mitcad#6897); a block dragged three elements far with friction; a bend that
closes on itself. The gap's second order and a contact's stiffness are held to
differences, and the solve without the help to a soft and a free chain of
springs (the unit tests of `moving_gap.rs`, `nonlinear.rs` and `help.rs`).

The bend's two arms sway together some ten times more easily than they move in
any other way (by a calculation outside MitCad), so what is uneven in its mesh
shows. With all its cells cut the same way along the U the arms meet 0.024 mm
beside the middle at the full load, and as far on the other side with every
cell cut the other way. The tests' mesh is therefore cut from the middle of the
turn: the arms are each other's mirror image and do not lean at any step. When a
wall goes past the test's limit, the test prints each step's lean and both
walls (mitcad#7034).

Not here: creep and relaxation, the softening of the first stretches
(Mullins), heat in rubber, bolts in a nonlinear analysis.

## Phase 4: contacts that open and slide, bolt preload (mitcad#3278)

Written from Wriggers, "Computational Contact Mechanics" (penalty and
augmented Lagrange methods, the return map of Coulomb friction), Laursen,
"Computational Contact and Impact Mechanics" (Uzawa's augmentations), Puso
and Laursen (mortar-type weighted gaps), Simo and Laursen (augmented
Lagrangian friction), Johnson, "Contact Mechanics" (Hertz).

- **Contact types** (`ContactKind`): besides `Bonded`, `Separating` (opens;
  no sliding while touching), `Frictionless` (opens, slides freely) and
  `Friction { coefficient }` (Coulomb). `contacts::tie` ties only the bonded
  ones; a problem with another is solved by `contact_analysis`
  (`solve_static` and `solve_static_with_temperature` take it there by
  themselves; `solve_contact_static` also takes bolts and gives the
  contact results). The rigid-motion check takes such a contact (and a bolt
  connector) as joining its bodies.
- **Surface to surface, mortar-type** (`contact_analysis`): the slave
  side's (the finer) integration points projected onto the master side's
  six-node triangles (inside the master surface, within the tolerance,
  normals facing each other), the gap along the master's normal and the
  relative displacement weighed by each slave corner's linear function: one
  contact point per slave corner with its weighted gap. One constraint per
  integration point would over-constrain six-node faces (more
  constraints than nodes: the contact locks and the multipliers do not
  settle); one per corner is fewer, and a uniform pressure is carried
  exactly. Small sliding: the pairing and the normals are kept.
- **Augmented Lagrange** (recorded choice): `p = max(0, λ̄ − ε g)` with ε
  ten times the softer side's plane-strain modulus over the slave
  triangle's size; the tangential traction `λ̄_t − ε (s − s₀)` sticking,
  `μ p` along it sliding (the return map). After Newton's iterations
  converge (the residual below 1e-8 of the forces, or below 1e-6 and no
  longer halving at the solve's rounding), the pressures and the sticking
  points' tractions become the multipliers (a sliding point's traction is
  μ p whatever ε) and the step is solved again until the penetration is
  below 1e-7 of the model's size (or the multipliers change by less than
  1e-6). The result does not depend on ε. Without sliding friction the
  system is symmetric positive definite for both solvers; a sliding point's
  consistent tangent (its friction following its pressure, `μ ε t̂ nᵀ`) is
  unsymmetric and solved by restarted flexible GMRES
  (`solver::solve_gmres`) preconditioned by the factor of the symmetric
  part (mitcad#3722: faer's sparse LU, its ordering by the columns alone
  and its fill bounded by the structure of AᵀA, is far slower on a 3D
  stiffness matrix than the LDLᵀ factor; the UI test's plate and block
  stayed at factorizing past its five minutes). Leaving that part out lets
  one iteration's pressures load the next with their friction: a block
  pushed by its top tips, its pressures swing and the iterations diverge
  (seen in the sliding block's trace). A study that forces the iterative
  solver keeps the symmetric part. A direct factor is kept from one Newton
  iteration to the next (and through the augmentations) as GMRES's
  preconditioner while GMRES converges with it within one restart cycle
  (30 iterations; a solve with the factor costs a small share of a
  factorisation), and is made anew otherwise; each solve with and without
  the weak springs factorises its first matrix, so that a body its
  contacts do not hold is still refused by its zero pivot. The trace
  (`MITCAD_TRACE_CONTACT`) says per iteration whether the factor was kept
  and GMRES's iterations, the points that closed, opened, began to slide
  or stuck again, and a line search's step.
- **One factorisation** (mitcad#6543, `contact_reduction`): the bodies'
  stiffness is the same in every iteration, load step and case; only the
  contact points' rows (three each) and the bolt connectors' (one each)
  change. The bodies with every point sticking are factorised once, with
  the rows' answers `Z = A⁻¹ Bᵀ` and `S = B Z`, and each iteration is solved
  exactly from them by the Sherman–Morrison–Woodbury identity: a dense
  system of the rows whose tangent differs from sticking's. Its residual is
  checked in the full equations (1e-9 of the forces). It is used where the
  direct solver is, when the rows fit in the memory allowed and their
  solves take less work than the factorisations they save
  (`SymbolicLdlt::factor_work`). A system singular within the rows' rounding
  (a body its contacts do not hold), bodies that only a connector holds and
  the iterative solver go the way above, each iteration's own matrix
  factorised; so a refusal is still a zero pivot's.
  A connector's stiffness couples every node of its two end faces: a dense
  block over all of them, 36 million entries for a face of 2000 nodes. It
  is in a matrix only where such a system is factorised with it.
  `ContactSolution::factorisations` lists the factorisations, each with why
  it was needed.
- **Faces that touch start closed** (mitcad#6543): a point's gap at the
  start within 1e-12 of the coordinates it comes from is their rounding, of
  either sign, and is taken as zero. Taken as it was, most points of two
  faces lying on each other started open, and the first iteration let the
  body hinge on the few others and the weak springs.
- **Line search** (mitcad#3722): a Newton step that changed no point's
  status is the step of a smooth system with its consistent tangent, so a
  short enough share of it lowers the residual. When the whole step does
  not (Armijo's condition, 1e-4), it is halved up to six times and the
  share with the smallest residual is taken. A sliding point's direction
  turns sharply near the friction limit: on a plate and a block pressed
  together by a bolt connector, where every contact point slid, whole
  steps went back and forth between two states at 2 % of the forces for
  60 iterations. A step that changed statuses is taken whole, as the
  contact's active set moves on. The weak springs' iterations stop below
  1e-4 of the forces once an iteration changed no status (they only find
  the points that touch); the iterations without them converge to 1e-8.
- **Load steps** (`ContactSettings::steps`; none: 1 without a separating or
  friction contact, 4 with one), the loads and the supports' prescribed
  values ramped; each step starts from the return map's history (an open
  point closes where it is then, a sliding one goes on from where it slid
  to, a sticking one keeps its anchor). A body held only by contacts is kept by weak springs
  (1e-6 of the penalty) until its contacts close; they are taken away before
  the step converges, and a body its contacts then do not hold is refused
  in words.
- **Bolts** (`bolts`, `Bolt`): a bolt body cut at a pretension section (the
  nodes its upper and lower elements share doubled, joined by
  `u_upper = u_copy − δ d`: δ an unknown under a force preload, given
  under a shortening, kept when locked; the bolt force the generalised
  force on δ), or a connector between two sets of faces (an axial bar
  `E A / L` between the faces' area-weighted mean motions, its force spread
  as a uniform traction). With bolts the first case is `Preload` (no
  external load, prescribed values held at 0); every load case starts
  from it with the bolts locked. A section through nodes held along the
  shank, or tied, is refused; one across a symmetry plane is taken.
- **Results** (`ContactResults`, one `ContactCase` per case): pressure,
  gap, sliding distance and status (open, sticking, sliding) at the
  contact sides' nodes (the slave corners' own, the others interpolated),
  each contact's normal and friction forces, largest pressure and
  penetration, touching and sliding areas, each bolt's force and
  shortening; `contact_surface_field` colours the outside by them
  (`ContactQuantity`). The results file (version 5) keeps them.

Tests: `tests/contact` (one test binary): Hertz's cylinder on a plane (a quarter
section graded towards the contact, one layer in plane strain on a stiff block:
the pressure at the touching point and the inner half's mean within 3 % on the
fine mesh, the touching width closer than on a coarse one, the normal force), a
block sliding with friction (the push μ N exactly on two meshes, a small push
sticking, frictionless and separating contacts), a bolted joint (bolt and member
side by side under a stiff plate, Poisson's ratio 0: the preload, the bolt force
rising by `k_b / (k_b + k_j)` of the pull, the joint opening past the separation
load, by force and by shortening, with a bolt body and with a connector), what
the contacts refuse, the results file and the contact field, and the
factorisations' number (a work cap). The one factorisation's results are held to
the changed system's own equations (`src/contact_reduction.rs`).

## The sparse direct solver (mitcad#3331)

The direct solver is faer's sparse LDLᵀ factorisation (faer 0.24, MIT;
without its threads, a large one shared among the cores by our own code, see
below), in place of the envelope (skyline)
factorisation after a reverse Cuthill–McKee ordering it had before.

- **When it is used:** by the static and thermal analyses whenever its
  memory (`SymbolicLdlt::factor_memory`) fits in the limit and in 2 GiB
  (`DIRECT_PREFERRED`; 1 GiB until mitcad#8150, where a thin tube beyond
  it took 51 s of conjugate gradients and a slightly smaller one 1 s with
  its factor), or when it is
  chosen; otherwise the iterative solver, when that fits; otherwise the
  direct one, when it fits in the limit alone; otherwise the
  model is refused in words with its size. Modal and buckling analyses
  always use it (the shift-invert operator and the Sturm check need a
  factorisation) and are refused when it does not fit.
- **Ordering and analysis:** approximate minimum degree on the graph of the
  nodes, whose components have one pattern (on the matrix' own graph when no
  rows share one); the symbolic analysis gives the factor's pattern and
  whether the factorisation runs column by column (simplicial) or in dense blocks of
  columns with the same pattern (supernodal), whichever is cheaper for
  the pattern. The fill of a tetrahedral mesh grows far more slowly than
  an envelope's, so larger models fit the direct solver.
- **Pivots:** no pivoting and no regularisation. A pivot not above
  `1e-14` times the matrix' own diagonal entry (not positive, for the
  positive definite stiffness; zero, for a shifted matrix) is refused as
  singular at the equation's node and component, in elimination order as
  before; the negative pivots of a shifted matrix are the Sturm count.
- **Several cores** (`supernodes.rs`, mitcad#7082): a supernodal
  factorisation of at least `1e9` multiplications (some tenths of a second)
  uses faer's analysis, its layout of the values and its dense kernels, but
  shares the supernodes itself, among at most eight threads (`parallel`'s
  pool). The branches of the elimination tree, each with at most a 32nd of
  the work, are calculated side by side; the few large supernodes above them
  one after another, in panels of 64 columns side by side. How the work is
  cut depends on the pattern alone and each panel takes its shares in one
  order, so the factor is the same to the bit on any number of threads. faer's
  own threads were not taken: they work inside one dense block at a time, not
  on the branches, and wait by spinning, which a busy computer pays for. A
  pattern whose branches are not on their own is left to faer.
- **Solves on several cores** (`supernodes/solve.rs`, mitcad#7084): a factor
  shared so is also solved with so, by one or several right-hand sides at a
  time. Forwards, each group of branches is solved on a vector of its own,
  side by side; what they take from the rows above is added up in the groups'
  order, and the large supernodes follow one after another, 256 columns at a
  time, the rows below those cut into parts of `2^16` values side by side.
  Backwards it is the other way round, the parts cut by columns. A thread is
  started for each million values read. The parts depend on the pattern
  alone, so a solution too is the same to the bit on any number of threads. An
  eigen analysis solves some 30 times or more with one factor, each solve
  reading the whole factor twice; `MITCAD_SOLVE_STAGES=1` tells how long the
  factorisations and the solves of a study took (`DirectTimes`), and
  `cli.simulation_modal_large` prints it for a large modal study: in its first
  bundle check, solved this way, 30 solves took 0.95 s and 2 factorisations
  1.22 s of the 4.6 s after the meshing.
- **Cancel:** the solver checks the flag before and after the factorisation
  and each solve, a factorisation on several cores also before each
  supernode. faer's own does not check it.

Tests: `tests/solver/sparse_direct.rs` (grids of 27 to 2744 unknowns solved to a
relative residual below `1e-12` with a fill far below the dense triangle, the
negative pivots of shifted grids against their known eigenvalues, the solver
choice and the refusal following the factor's size), `src/solver.rs` (a shared
factorisation against faer's: the values, the negative pivots, the singular
unknown, the same to the bit on one, two, three and eight threads, stopped by
Cancel; a shared solve against faer's in the same way, of one right-hand side
and of five), `src/supernodes/solve.rs` (a supernode wider than one part
against its equations), and the existing static, eigen, bonded and thermal
tests, which run the direct solver unchanged.

## Nearly flat curved elements (mitcad#6764)

`element::smallest_jacobian_ratio` gives a curved element's smallest
Jacobian over its straight-sided shape's, anywhere in it (the determinant is
a cubic; its Bernstein coefficients bound it, the element is halved until
the bound meets a value found). Below `NEARLY_FLAT`, a tenth, the mesher
straightens the element's edges (`core/tetmesh`). `quality::flat_at_peak`
names the bodies whose largest stress is read at or near such an element,
for a mesh that still has one: the results' warning. Tests:
`src/element.rs`, `src/quality.rs` through the model API's
`simulation_warnings`, and `cli.simulation_flat_corner_reported`, the
reported plate.

## The elements' quality for Show Mesh (mitcad#3352)

`quality`: each element's radius ratio (three times the inscribed sphere's
radius over the circumscribed one's, from its corners: 1 for a regular
tetrahedron) and its six interior dihedral angles, the worst elements by
radius ratio, and the outside of a mesh for Show Mesh
(`quality_surface`): every boundary face of an element with six vertices
of its own valued by the element's radius ratio, so that an element's
color does not blend into its neighbors', and the element edges on the
outside (corner to mid-edge node to corner), each once. The tests in the
module: a regular tetrahedron's ratio 1 and angles arccos(1/3), a corner
tetrahedron's right angles, a sliver found worst, the outside of one
element with its four faces and six edges.

## Topology optimisation (mitcad#3281)

Phase 7 of mitcad#1335 (section 13), in `topology/`. Written from the SIMP
papers (Bendsøe and Sigmund, "Topology Optimization", 2003; Sigmund, "A 99
line topology optimization code", 2001; Andreassen, Clausen, Schevenels,
Lazarov and Sigmund, "Efficient topology optimization in MATLAB using 88
lines of code", 2011; Liu and Tovar, "An efficient 3D topology
optimization code written in Matlab", 2014), Wang, Lazarov and Sigmund
(Heaviside projection, 2011), Langelaar (the additive manufacturing
filter, 2017), Amir, Aage and Lazarov ("On multigrid-CG for efficient
topology optimization", 2014), Notay (flexible conjugate gradients, 2000),
Taubin (λ|μ smoothing, 1995) and Ericson (the closest point of a
triangle). No code of other optimisers is read.

- **Problem** (`optimise`): a static problem (`StaticProblem`: its bodies
  are the design space, all of one material) and `TopologySettings`:
  minimum compliance (the loads' work summed over the load cases) for a
  target share of the design space's volume. Refused in words: gravity
  (the weight changes with the shape), a prescribed displacement other
  than 0, bodies of different materials, preserved regions that alone
  take more than the target, a symmetry plane outside the design space.
- **Grid** (`grid`): voxels of one size over the design space's box,
  symmetric about each symmetry plane (the plane on voxel faces with as
  many voxels on each side), padded at the high end of each axis by at
  most an eighth so that the multigrid can halve it. The automatic size
  goes a whole number of times into the box's thinnest side (into the
  longer part of it beside a symmetry plane), so that a plate keeps its
  thickness; `body_volumes` compares the bodies' volume with their
  voxels'. A voxel belongs to a
  body when its centre lies inside the body's surface (the boundary of
  its tet10 mesh): the winding number of the crossings along a column of
  centres, nudged off the triangles' edges. Kept full (`Role::Solid`): the
  voxels within the offset (plus half a voxel's diagonal) of the faces of
  the supports (not frictionless ones, most often symmetry planes) and
  loads and of the faces and points the settings name, and whole bodies;
  empty (`Role::Void`): outside the design space, and every voxel an obstacle
  is in or passes through (`grid::touched`; a kept voxel stays kept).
  `filled_faces` counts the bodies' faces lost to their own voxels: the walls
  of holes and gaps thinner than a voxel. `rounded_wall` (`topology/walls.rs`)
  measures the flat walls across the axes one by one, along rays through the
  voxels' centres, as walls rounded up and down hide each other in the
  volume.
- **Loads and supports:** a load on faces as forces at points over its
  faces, the tractions of its consistent nodal forces integrated over the
  faces cut into curved triangles no longer than a voxel
  (`loads::face_point_forces`); other loads as their consistent nodal
  forces on the tet10 mesh; each force given to the eight nodes of the
  nearest voxel that is not empty with trilinear weights (the resultant
  kept). Each held direction of a tet10 node held at the nearest corner
  of that voxel, and on a support's faces every voxel node within half a
  voxel of them (a corner of a voxel that is not empty) held in the
  directions the face's own supports give the nearest held node of its
  triangle (not those of another supported face that node lies on the edge
  to); the directions of a node made orthonormal. A mesh coarser than the
  voxels would otherwise hold a fixed face at its few nodes, as pins, and
  load a face at its mid-side nodes (a tet10 face's corners take none of a
  uniform traction), and its voxels would come out far more compliant than
  the same shape solved as a body.
- **Element** (`hex`): the trilinear brick, 2×2×2 Gauss points, one
  matrix for modulus 1 scaled per voxel by SIMP's
  `E_min + ρ³ (E − E_min)`, `E_min = 10⁻⁹ E`.
- **Solver** (`multigrid`): `(P K P + s (I − P)) u = P f` with `P` the
  projector onto each held node's free directions (exact supports in any
  direction, no penalty), solved by flexible conjugate gradients
  (Polak–Ribière) preconditioned by a geometric multigrid V-cycle. The
  finest level is matrix-free (each voxel adds its part to its nodes,
  "The voxel solver's speed" below); the coarser levels are the Galerkin
  products `Πᵀ A Π` of the trilinear interpolation, one dense 24×24 matrix
  per coarse voxel, built voxel by voxel (the held part included at the
  first coarse level); an axis whose voxels run out is no longer halved
  (semi-coarsening). Smoothed before and after by the Chebyshev polynomial
  of the fourth kind of degree two in `D⁻¹ A` (`D` the nodes' 3×3 blocks;
  Lottes 2023) up to `1.2 λ`, `λ` by power iteration; the coarsest level by a
  banded Cholesky factor in the order of its smallest axis first (`band`), or
  Jacobi-preconditioned CG when that band would be too wide. The grid is
  halved until that factor is cheap, no farther. Each load
  case starts from its last three designs' displacements; large grids are
  computed in parallel. The memory is estimated before the grid is made
  and refused over the limit (`FeaError::TooLarge`).
- **Densities** (`design`): one variable per group of voxels that must be
  equal (mirror images across the symmetry planes; a column along the
  extrusion direction), the density filter (weights `r − d` over the
  design space; with an extrusion, in the cross-section), the Heaviside
  projection (`η = ½`), the milling constraint (the cumulative maximum
  from the tool's side, its sensitivity to the voxel it came from) and
  Langelaar's overhang filter layer by layer from the first layer that
  holds design (the support region the voxels below within the overhang
  cone: the one under and, at 45°, its four neighbours). The
  sensitivities go back through each step exactly (tested against
  differences).
- **Update:** the optimality criteria method (`UpdateMethod`, recorded in
  the results): `x √(−∂c/∂x / (λ ∂V/∂x))`, move limit 0.2, `λ` by bisection
  on its logarithm until the projected densities' volume is the target. β
  doubles from 1 to 16 when the design changes by less than 0.01 or after
  50 iterations. At β 16 the move limit starts at 0.05 and halves every
  ten iterations down to 0.001 (OC with the projection otherwise keeps a
  few voxels flipping between solid and void), and the
  optimisation converges when no variable changes by more than the
  tolerance (0.01) or its compliance has settled (ten iterations at β 16
  within a thousandth of each other, the volume on its target), else ends
  at its iteration limit (`TopologyStatus`).
- **Progress and stopping:** `Stage::Optimise` with the share of the
  iterations; an observer sees each iteration's densities and history
  (`TopologySnapshot`); a cancel during the optimisation returns the last
  design analysed as the result (`TopologyStatus::Stopped`), before the
  first one `FeaError::Cancelled`.
- **Shape** (`iso`): marching tetrahedra on the lattice of the voxels'
  centres padded with an empty layer (six tetrahedra per cube about its
  diagonal, the same in every cube), each vertex at least a twentieth of
  its edge from either end, so the surface is closed and every edge has two
  triangles; Taubin's smoothing (λ 0.5, μ −0.53); closed pieces enclosing
  less than eight voxels dropped. The empty layer pulls the surface inwards at
  the design space's faces where a voxel there is not full. A lightest shape is
  cut flush with them instead (`iso_surface_within`, mitcad#7197): the
  space's faces close the surface, on a lattice of half voxels whose values are the
  means of the space's voxels that meet there (`flush.rs`). Its members are
  a few voxels thick, and pulled inwards they were the thinnest at their edges and
  uneven along their length. Four of Taubin's steps smooth there as far as one here.
- **Results file** version 7 (9 since mitcad#4810, below): the grid, each voxel's role and density, the
  history, how it ended, the method, the penalty, the design space's
  volume, the target and the shape's check (`Verification`, made by the
  model: the shape meshed and solved as a static study, its compliance
  against the voxels' of the design cut at the shape's threshold).

`compliance_of` gives the compliance of any densities on a voxel model
(reference designs, the result analysed again). `TopologyResult::load_path`
takes out the material above a threshold that no chain of such voxels,
joined by their faces, links to a supported voxel (`anchors`, kept in the
results file): it floats, carries nothing, and a body made of it could
move freely; the model's shape and its check use the load path only.

Tests: `src/topology/tests.rs` (the voxel element: symmetric, no work in rigid
motions, a uniform stretch's energy; the multigrid solver against a dense direct
solve with moduli from solid to nearly void, nodes held in all directions and in
one oblique direction, within 1e-7, a warm start taking no iteration; the
sensitivities through the filter, the projection, symmetry, extrusion, milling
and the overhang filter against central differences; milled densities growing
along the tool, printed voxels no denser than their supports; the grid's
symmetric placement and padding; stopping after the third iteration with its
design; a small cantilever converging to its volume, mostly solid or void),
`core/voxel` (`src/iso.rs`: a ball of voxels as a closed surface of genus 0
within 6 % of its volume, a speck dropped, a bar flush with the faces of its
space, a slanted one with straight sides, any densities in any space closed) and `tests/topology/` (the MBB beam
of the papers; a bent bar's supports and load on every voxel of a coarse mesh's
faces, a plate's thickness; a cantilever milled from both sides, an obstacle
empty and a kept face full; what is refused; the results file).

## Phase 6: beams, shells and mixed models (mitcad#3280)

Written from Przemieniecki, "Theory of Matrix Structural Analysis" (the
Timoshenko beam's stiffness), Dvorkin and Bathe, "A continuum mechanics
based four-node shell element for general nonlinear analysis" (1984) and
Bathe, "Finite Element Procedures", section 5.4 (MITC4), Timoshenko and
Goodier, "Theory of Elasticity", and Pilkey, "Analysis and Design of
Elastic Beams" (the section's torsion and flexure problems), Dunavant's
triangle rules, Ericson's point–triangle distance.

- **Sections** (`section`): a polygon with holes, meshed by a conforming
  Delaunay triangulation of our own (Bowyer–Watson; the outline divided
  to the element size, a staggered grid inside, a missing boundary segment
  split until every one is an edge) into quadratic triangles. Area,
  centroid, second moments and principal axes (axis 1 the one nearest to
  y) exactly; the torsion constant `J = I_p − ∫|∇ω|²` from the warping
  function, the shear centre where the warping is orthogonal to y and z
  (Trefftz), the shear areas from the flexure problem's shear stress
  (Poisson's small terms left out: exact for ν = 0, 5/6 of a rectangle),
  and the largest shear stresses per unit torque and shear force. The
  default element size puts two elements across a wall (`A/P`) and at
  least twelve across the whole.
- **Beams** (`beam`): two nodes of six degrees of freedom, the exact
  Timoshenko stiffness (`Φ = 12 E I / G A_s L²`; no shear locking, exact
  nodal values for end loads and even loads along it), in the section's
  principal axes, axial force and bending at the centroid, shear and
  torsion at the shear centre, both carried to the nodes' line by rigid
  offsets; a pinned end's bending moments released by static
  condensation (torsion stays). Internal forces along the element
  (`forces_at`), the section's normal stresses at its outline's corners
  and an upper bound of the combined stress (`stress`).
- **Shells** (`shell`): MITC4, a director per node (the nodes' mean normal
  where the elements meet within 10°, each element's own at a fold),
  global rotations (shells meet at any angle and join beams directly), the
  transverse shear tied at the sides' middles, plane stress in the layers
  with Reissner's 5/6, 2 × 2 × 2 Gauss points; a small drilling stiffness
  (`1e-4 G t A`). Pressure and area loads, the stresses on both faces at
  the corners. A triangle splits into three quadrilaterals
  (`TRIANGLE_QUADS`).
- **Mixed models** (`structure`): structural nodes (six degrees of
  freedom) for beams and shells, the tet10 mesh's nodes (three) for
  solids; couplings of solid or structural nodes to a structural node,
  rigid (kinematic: the nodes move with it as a rigid body) or, onto solid
  nodes, distributing (the node follows their area-weighted mean
  displacement and least-squares rotation and spreads its force and
  moment over them, so a solid face under a beam's end keeps its own
  shape; a rigid one holds it flat and is stiffer); node supports per degree of freedom and phase 1's solid
  supports (their node bases); loads on nodes, along members, on shell
  elements (pressure, a force by area), gravity on all, and phase 1's solid
  loads. Every condition is eliminated: each degree of freedom is a linear
  combination of the unknowns plus a prescribed value, the element matrices
  are assembled through it and solved by `solver::prepare` (direct or
  iterative). A part held by no support is refused naming its member,
  shell or body, and one its supports still let move or turn as a whole with
  the motions they leave it, before the solve: rounding can hide a zero pivot
  in a large model. A hinge inside a part shows as a singular system, which
  names where it is free, or as a movement over ten times the model's size,
  which is refused too. Results per
  case: the nodes' displacements and rotations, the solids' displacements
  and stresses (per element and averaged), each beam element's internal
  forces and stresses at both ends, each shell element's stresses at its
  corners on both faces, the supports' reactions.
- **Results file** (`structural_results`, the file's version 6): each
  member's stations, each shell body's largest stresses, and the beam and
  shell bodies' surfaces with a displacement and stress at every point,
  for the results view.

`tests/structure/`: sections (a rectangle's torsion constant within 1 % of
Saint-Venant's series and converging, its shear areas 5/6, a round tube's
`J = I_p`, a thin channel's shear centre `3b²/(6b + h)` outside its web, a turned
rectangle's principal axes); frames (a cantilever's tip under a force and an
even load exact on one element and on ten, a propped cantilever by a pinned end,
a portal frame with fixed bases against the slope-deflection method within 1 %);
plates (a thin simply supported plate against Kirchhoff's Navier series, a thick
one against Mindlin's, each within 1 % on 16 × 16 elements and converging, the
bending stress on both faces within 3 %, a plate turned in space); mixed models
(half solid, half beam against Timoshenko's cantilever, a shell strip carrying a
beam).

The rest of phase 6 (mitcad#4809):

- **Held combinations** (`StructuralSupport::Held`): rows `[t, q]` per
  node, each holding `t · u + q · θ = 0` (a point of a face carried by the
  node at an offset `r` holds `e · (u + θ × r) = 0`, so `t = e` and
  `q = r × e`): a frictionless face, a pin's radial, tangential and axial
  directions, a displacement along turned axes. The rotation part is
  scaled by the model's size so that the rows' Gram matrix is well
  conditioned; its eigenvectors split a node's six degrees of freedom into
  held combinations and free ones, and the free ones are the node's
  unknowns. A node held by two supports in different ways is refused.
  Reactions are split between the supports by least squares.
- **Node forces** (`StructuralLoad::NodeForces`): a force and a moment
  per node (a moment, a remote or a bearing load spread by the model).
- **Bonded contacts** (`StructuralProblem::contacts`): the solid bodies'
  bonded contacts tied by the mortar tie of phase 3 (`contacts::tie_held`)
  after the couplings: the tied slave nodes are no unknowns, each a
  combination of its masters'. A contact that opens and slides is refused.
- **Member diagrams** (`StructuralResults::member_field`,
  `MemberQuantity`): the axial force, the shear forces, the torque and the
  bending moments along each member as a band of triangles standing on its
  line (a shear force along its own principal axis, a bending moment
  along the other), the member's body surface valued along it.
- **Results file** version 8: each member's line (`start`, `end`), its
  section's principal axes and the range of its body's surface points.

`tests/structure/held.rs`: rows along axes turned 30° hold as a support
along the axes does and node forces load as a load on the nodes, against
beam theory within 1 %; two bonded solid halves carrying a beam as one bar does
(within 1e-6), unbonded refused as held by no support; a plate held on one edge
and a bar on a frictionless face beside a held beam refused with the motions
left, and a bar swinging on a pinned member.

## Phase 8: compute backends and the GPU (mitcad#3282)

The iterative solvers run on a compute backend behind one trait
(`compute::ComputeBackend`, section 6 of mitcad#1335): a backend prepares
a system's inner solves (`InnerSolver`) for the sparse system with its
multigrid hierarchy and for topology optimisation's voxel system.

- **Chosen when the phase started (recorded): wgpu** (30, MIT OR
  Apache-2.0), compute shaders in WGSL over Vulkan, Metal and DX12, one
  code for Windows, Linux and macOS; CubeCL's CUDA and ROCm targets add
  nothing a cross-platform solver needs, and wgpu's portable shaders are
  plain text in this crate (`src/gpu/shaders.rs`). Built by the crate's
  default feature `gpu`; without it every solve runs on the CPU. Its
  crates' licences are in the packages' third-party notices; cargo-deny
  checks them.
- **A driver that ends the program is not opened** (mitcad#7746, in
  `mitcad-gpu`, so for the airflow solver too): the older line of Intel's
  Windows driver (the last two numbers of its version below 101.3000, as on
  UHD Graphics 620) stops the whole program inside `vkCreateDescriptorPool`
  while wgpu makes a Vulkan device: wgpu makes a pool without sizes for its
  layout without bindings, before any kernel. No error comes back that
  could be caught. Such a GPU is opened over DX12, and without DX12 the CPU
  solves.
- **CPU backend** (f64, the reference): conjugate gradients with the
  multigrid V-cycle (symmetric Gauss–Seidel smoothing) or, for voxels,
  the diagonal; it reaches the tolerance itself, as before.
- **GPU backend** (f32): the matrix and the whole multigrid hierarchy are
  copied to the device once per system; conjugate gradients run there
  with a V-cycle smoothed by Chebyshev polynomials of `D⁻¹ A` (degree 2
  before and after, over `[0.1 ρ, 1.1 ρ]`; Gauss–Seidel's sweeps wait for
  each color of nodes before the next), the coarsest level by its dense
  factor in one workgroup.
  The dot products and the scalars α and β stay on the device; the CPU
  reads the residual after each batch of iterations, a batch sized to
  about 0.1 s, so Cancel stops within a second. A solve's first batch is
  one iteration: several V-cycles together on a slow device could reach
  the time after which its driver stops it (2 s on Windows).
- **Solves at once** share the device, which is opened once. wgpu gives a
  buffer mapping's answer to whichever thread polls the device first, so
  `mitcad-gpu` waits for the answer after its own poll. It did not always
  before: a solve beside others could end as if the GPU had stopped, seen
  on Direct3D 12, where wgpu queries the memory left before it answers.
- **Mixed precision:** Apple GPUs have no f64 and consumer GPUs run it
  slowly, so the CPU keeps the solution and residuals in f64: an outer
  flexible conjugate gradient method (Notay 2000) whose preconditioner is
  the device's f32 solve to `1e-4`, each correction A-orthogonal to the
  last four, to the same tolerance as the CPU backend (criterion 4 of
  mitcad#1335: displacements within 1e-6 of the CPU's). Its products run
  on all the CPU's cores.
- **The choice:** `SolverSettings::compute` (`ComputeChoice`): `Auto`
  takes the GPU for a system of at least `GPU_MIN_DOFS` (200 000,
  proposed until measured on the reference machines) unknowns when a
  hardware GPU is there and the caller allows it (`Control::with_gpu`,
  the user's preference; the study's job passes it from
  `solve_simulation_study`'s `gpu`), the CPU otherwise; `Cpu` always the
  CPU; `Gpu` the GPU whatever the size, a software adapter (Mesa's
  lavapipe) when there is no hardware one (comparisons, tests). A system
  larger than the device's buffers or memory is solved on the CPU by
  `Auto` (a choice by size, as direct or iterative); `Gpu` refuses it. That
  is known while the system is copied, before the first step: each buffer's
  error is looked at before its memory is touched, and the copies are
  carried out before the system counts as ready (`mitcad-gpu`'s
  `Device::buffer`, `filled` and `uploading`, mitcad#7295). The copies are
  carried out whenever about 256 MiB of them wait (mitcad#7313): wgpu keeps a
  second copy of each filled buffer until then, and all of them at once would
  need the system's memory twice. What was made is
  freed first, and the solution names the GPU that was too small
  (`gpu_full`; `solver.fallback` in the API). So it goes with a system whose
  copy on a GPU that uses the computer's own memory (every adapter but a
  discrete one) does not fit beside the hierarchy in
  `SolverSettings::memory_limit` (`compute::Footprint`, mitcad#7364). Where
  the computer has no memory for the CPU's vectors either, the solve is refused
  (`GpuFailure::NeitherFits`). A device that stopped is opened again for the
  next solve (`Kept`). Tests plan the faults (`mitcad_gpu::testing`). A
  device that fails while solving stops the solve with that reason in
  words, which name the preference that solves on the CPU; the solve is
  not started again on the CPU by itself. The device's own error (wgpu's
  words, or why the device was lost, and the seconds waited) is in
  `GpuFailure::Stopped`, on standard error and in the app's log
  (`Simulation GPU fault in …`). Meshing, assembly and the direct factorisation stay on the CPU.
- **Voxel system** (`voxel`, for phase 7's topology optimisation): a
  structured grid of cubic trilinear hexahedra, each voxel's stiffness the
  element matrix times its factor (SIMP), never assembled: the product is
  summed node by node over the voxels around each node, the same on the
  CPU (all cores) and the GPU. `VoxelSolver` solves it with conjugate
  gradients preconditioned by its diagonal, from the previous solution
  when given one. Phase 7's own multigrid for the voxel grid
  (mitcad#3281) is not part of this: its levels would go through the same
  backend when they come.

Tests: `tests/solver/gpu_backend.rs` (a cantilever, a Poisson system over
several levels and a voxel cantilever with a warm start solved on the CPU and
the GPU at `1e-12`: the displacements within 1e-6 of the largest; the device
named, cancel, the preference and the size keeping the CPU; several solves at
once on one device), `core/tetmesh`'s
`gpu_backend_matches_the_cpu_on_the_phase_1_cases` (the linear static verification
cases: cantilever, patch, Lamé, Kirsch, NAFEMS LE1 and LE10, the same 1e-6), and
the unit tests of the hexahedron, the matrix-free product and the Chebyshev
polynomial. A machine without any GPU adapter skips the comparisons and says so
(`MITCAD_FEA_REQUIRE_GPU` makes that a failure); a GPU the backend cannot use
fails them, also beside a software adapter. `test_gpu.rs`'s unit tests check
without a GPU that a requirement which is not met fails (an emulated adapter
only, none, a failed one) and that a solution which cannot be compared (a value
that is not finite, a missing node, nothing that moves) is never within the
limit; the ctest `core.fea_gpu_rules` (`gpu-check-test.cmake`) checks what
`gpu-check.cmake` finds on machines made of files, and its verdicts.

**The solving device and the GPU check (mitcad#3882):** every solution
names the device its solves ran on (`StaticSolution::device`,
`ThermalSolution::device`, `StructuralSolution::device`): `CPU`, or the
GPU's adapter with the graphics interface it ran through (`… (Vulkan)`,
`… (Metal)`, `… (DX12)`), and `(…, emulated on the CPU)` for a software
adapter. The direct solver, the eigen solvers and topology
optimisation's own multigrid run on the CPU. The results file keeps it
(version 10). The ctest `core.fea_gpu` (`gpu-check.cmake`) runs the GPU
comparisons above with `MITCAD_FEA_REQUIRE_GPU` set, so a machine that
has an adapter fails when the backend loses it. The variable is set by
hand, or on Linux found by the test itself (mitcad#5694): the Vulkan
loader with Mesa's lavapipe, or with a hardware driver and a GPU device
node. The test keeps to the machine of the run (its label `here-only`),
as the cluster nodes have no Vulkan driver.
Elsewhere, and on Windows and macOS without the variable, the test
says plainly that it is skipped, and why. Criterion 4 on real
adapters (the Metal run: largest difference 1.93e-11) is recorded in
mitcad#3882.

**Criterion 4 on a hardware adapter, and its record (mitcad#5694):**
`test_gpu.rs` holds the rules both crates' comparisons follow, tested
without a GPU. `MITCAD_FEA_REQUIRE_GPU` unset: compared where an adapter
is, skipped and said elsewhere; `hardware`: the comparisons must run on a
hardware GPU (discrete or integrated), and an adapter emulated on the CPU
(lavapipe, WARP) or a virtual one fails them, so an emulation is never
counted as criterion 4 on a real adapter; any other value: any adapter,
an emulated one counting (a check of the GPU code); `0`: skipped on
purpose, which the test says. A GPU the backend cannot use (its device
refused, its kernels not compiling) fails the comparisons whatever the
requirement, also when lavapipe could take its place. On Linux,
NVIDIA's driver with its device node makes the found requirement
`hardware`, and the log names the kernel module's and the driver
library's versions, which must match for the adapter to open. Where they
differ (a driver updated, the machine not restarted) that driver is not
counted and the comparisons run on lavapipe, which the record says. Other
device nodes and lavapipe make it `1`. Each comparison appends its row to
the record `MITCAD_FEA_GPU_RECORD` names before its result is asserted;
`core.fea_gpu` writes it as `fea-gpu-record.md` in the core build folder
(`build/dev/core/`): the machine, the requirement and `WGPU_BACKEND`, a
table of each comparison (the adapter with its graphics interface, its
type, the size, the largest relative difference, whether it is within
1e-6), and the verdict, either "criterion 4 on a hardware adapter:
passed" with the largest difference or that the comparisons ran only on
an emulated or virtual adapter; the log shows the same. The commands of
the run on each platform are in
[development.md](../../docs/development.md#the-gpu-comparison-on-a-real-adapter).

## Section views of results (mitcad#3881)

`cut.rs`: a plane through a surface field (`CutPlane`, the side its
normal points to taken away) and `section_field`: the outside's triangles
behind the plane kept, those it crosses clipped to it (values interpolated
along the cut sides, the new vertices shared along each cut side), and the
cut face where the plane crosses the elements: each tet10 split into its
eight linear sub-tetrahedra (the corner ones and the inner octahedron split
along the diagonal between the mid nodes of edges (0, 2) and (1, 3)), a
crossed sub-tetrahedron giving a triangle or a quadrilateral facing along
the normal, its values interpolated linearly. Everything at the places the
nodes are drawn (`surface::drawn_places`), so a section is of the shape the
view shows. `surface::node_values` and `thermal::thermal_node_values` give
the values per node the cut face needs. Tested on one tet cut across x: the
cut face is the exact section (area and values), the kept outside the exact
remainder.

## Topology optimisation, the rest (mitcad#4810)

Follow-up of [Topology optimisation](#topology-optimisation-mitcad3281),
in `topology/` too. Written from the papers named there and Svanberg ("The
method of moving asymptotes — a new method for structural optimization",
1987; "MMA and GCMMA — two methods for nonlinear optimization", 2007), Le,
Norato, Bruns, Ha and Tortorelli ("Stress-based topology optimization for
continua", 2010) and Holmberg, Torstenfelt and Klarbring ("Stress
constrained topology optimization", 2013). No code of other optimisers is
read.

- **Directions** (`design::Direction`, any unit vector; `Direction::axis`
  for the axes): the voxels are ordered along a direction by the grid
  axis it runs most along (its main axis), one layer per step. A line
  along the direction is the voxels whose centres, moved back along it to
  the first layer, round to the same voxel there; each layer holds at
  most one voxel of a line, and along an axis the lines are the grid's
  columns, as before. An extrusion joins each line's design voxels into
  one variable and filters within the layers, weighted by the distance
  across the direction, so the filtered densities stay equal along the
  lines (integer offsets within a layer move every voxel of a line to the
  same other line). Milling takes the cumulative maximum along the lines.
  The overhang filter's supports are the voxels of the layer below whose
  centres lie within the cone of half-angle 90° − the overhang angle about
  the build direction (always the one nearest to it); the build plate is
  the plane across the build direction through the lowest voxel of the
  design space, and the voxels within one voxel of it rest on it. Along
  an axis all of this is what it was.
- **Two-sided milling** (`Milling::two_sided`): the smaller of the
  cumulative maxima from either end of each line, its sensitivity to the
  voxel it came from: the density rises and then falls along the line, so
  every void opens to one end.
- **Stress constraint** (`stress`, with `TopologySettings::min_safety_factor`
  and the material's yield strength, else refused in words): each design
  voxel's von Mises stress at its corners, where a bent member's surface
  lies (mitcad#6645), from the solid material's strain,
  times `ρ^½` (the relaxed stress, so a void carries none); their P-norm
  over the load cases (P = 8), scaled by the largest stress over it
  (adaptively: half the new ratio and half the last), held under the yield
  strength over the factor. The preserved voxels are left out: their held
  and loaded points have no finite stress and the optimisation cannot
  change them. Sensitivities by the adjoint method (one more multigrid
  solve per load case, warm-started like the displacements).
- **The method of moving asymptotes** (`mma`, `UpdateMethod::Mma`) updates
  the design when there is a stress constraint: the compliance over the
  first iteration's as the objective, the volume over its target and the
  stress measure as constraints, each with an elastic variable (cost
  1000); asymptotes half a range away at first, then moved out by 1.2 and
  in by 0.7 (within 0.01 and 10 ranges), the subproblem's bounds a tenth
  of the way to them and within the move limits of the optimality
  criteria (so the projection's continuation and the final halving work as
  before); the subproblem solved through its dual by Newton steps on the
  free multipliers with the exact Hessian, projected onto `λ ≥ 0` and
  halved until the dual rises. Each iteration's largest design-voxel
  stress is recorded (`TopologyIteration::stress`; with the optimality
  criteria too), and the limit (`TopologyResult::stress_limit`).
- **Results file** version 9: each iteration's largest stress after its β,
  the method's code 1 for the method of moving asymptotes, the stress limit
  after the target.
- **The filter's offsets** stop at the grid's extent (a slab one voxel
  thick no longer runs the filter over offsets across it; the weights are
  unchanged).

**The benchmark against the published value** (`tests/topology/benchmarks.rs`,
mitcad#1335 section 16): the MBB beam of Andreassen et al. (2011, their
figure 3: the density filter of radius 0.04 times the width, volume
fraction 0.5, penalty 3, the optimality criteria with a move limit of 0.2,
done at a change of 0.01) is built as their discretisation: one layer of
voxels, every node held across it, which makes the trilinear brick their
bilinear square in plane strain, with the material that turns plane strain
into their plane stress (`E′ = E (1 + 2ν) / (1 + ν)²`, `ν′ = ν / (1 + ν)`).
Optimised with the projection off (the paper's density filter variant), its
compliance is held within 1 % of the published 233.71 on 60 × 20 elements,
with the same shape (the chords, the holes). The
paper's Heaviside variant uses another projection (Guest's, β to 512) than
ours (`tanh`, β to 16) and is not compared. The benchmark and the
manufacturing constraints' tests (`tests/topology/constraints.rs`; few
iterations, as each constraint holds in every design)
are ctests of their own with a longer timeout and a budget of 100 s each in
a bundle check (mitcad#6549), `core.fea.topology_benchmarks` and
`core.fea.topology_constraints`, beside `core.fea.rest` (and
`core.fea.parts`, which checks that the three hold each test once).

Tests: `src/topology/tests.rs` (sensitivities through an oblique extrusion,
two-sided and oblique milling and an oblique build direction against central
differences; an oblique extrusion's densities equal along its lines, a tilted
build resting on the lowest voxels and dropping what hangs; the stress measure's
sensitivities against differences; a stress-limited cantilever held near its
limit, below the free design's stress, by the method of moving asymptotes),
`src/topology/stress.rs` (the stress at a voxel's centre is the element's; von
Mises' derivatives), `src/topology/mma.rs` (a constrained quadratic reaching its
optimum and multiplier), `tests/topology/` (the MBB beam against its published
compliance; a cantilever milled from both sides with no closed void; the results
file with the method, the limit and the stresses).

## The results viewer's quantities, iso-surfaces and outline (mitcad#5178)

- **Quantities** (`surface::Quantity`): besides the displacement, von
  Mises, the largest and smallest principal stress and Tresca, each stress
  component (`StressComponent`, `SymTensor`'s order xx, yy, zz, xy, yz,
  zx), the middle principal stress, each strain component
  (`StrainComponent`; the shear ones engineering, twice the tensor's) and
  the von Mises equivalent strain (`SymTensor::equivalent_strain`,
  √(⅔ e′ᵢⱼ e′ᵢⱼ)); strains averaged at the nodes as stresses are.
  `Quantity::value` evaluates one at a place, `unit` names its unit.
- **Iso-surfaces** (`iso`): each tet10 cut into eight linear tetrahedra
  through its mid-edge nodes, the level set of each found by marching
  tetrahedra (Doi and Koide, 1991), at the nodes where they are drawn.
- **Outline** (`surface::outline`): a surface's edges that one triangle
  has, or where its two triangles turn by more than an angle.

Tests: `tests/solver/results_io.rs` (a bar pulled by 50 MPa: its
components, strains and equivalent strain; the iso-surface of the
displacement across it, of the cross-section's area; the block's twelve
edges as its outline), `iso`'s unit test (a linear field's flat cut of
the right area).

## A printed part's infill and wall loops optimised (mitcad#6068)

`topology/infill.rs`: the infill density of a printed part by place, and
its wall loops, for the least compliance at the mass the part has with one
density everywhere, on the topology optimisation's voxel grid and solver.
The module's documentation gives each step and the papers behind it.

- `optimise_infill(problem, layout, body, settings, control, checker,
  observer)` takes a static problem of one body, the print and
  `InfillSettings`, tries each wall count of the range and gives
  `InfillResults`: the zones, every count tried, the uniform infill of the
  same mass, the density by voxel and the zones' closed nested surfaces
  (`zone_surfaces`). `checker` analyses a print for its safety factors:
  the model gives the static analysis with printed materials
  (`printed::zoned_materials`).
- Refused in words: gravity and rotation (the weight would change), supports that move,
  several bodies, a part with no interior or a shell over the budget at
  every count.
- Cancel after the first count keeps the best count so far (`stopped`).
- The store keeps the results (`VERSION` 12).

Tests: `src/topology/infill_tests.rs` (the levels, their assignment within the
budget, closed nested zones) and `tests/topology/infill.rs` (a cantilever denser
at its root and stiffer than with uniform infill, more walls for bending
sideways, refusals, the results file).

## Rotation and loads along blades and wings (mitcad#6074)

- **Rotation** (`LoadKind::Rotation`): every body turning steadily about an
  axis, the centrifugal force `ρ ω² r` of its mass integrated over the
  elements with the 14-point rule (exact on straight-sided elements). It
  needs the materials' densities, as gravity does. The radii are those of
  the shape as given. In a prestressed modal analysis it stiffens the body by
  the stress it makes, and takes `ω² M` across the axis from the stiffness, as
  a mass that moves off its circle is pulled out by that much more (Carnegie,
  1959; `point_mass::Turning`, also for point masses, without their own
  inertia). So a blade is softer in the plane of rotation than out of it, and
  a shaft past its critical speed is refused. The Coriolis force, which ties
  motions across and along the radius, is left out.
- **Along lines** (`LoadKind::Along`, `LoadLine`): what the air does to a
  blade or a wing, strip by strip along its length: a force at a place and
  a moment per strip. A load has one `AlongPart` for a propeller, one for each
  surface of an aircraft: its lines and the faces that carry them. The faces'
  integration points are given to a line (about an axis to the one that goes
  most nearly toward them, else to the one with the nearest strip) and to its
  strip at their distance (a radius about the axis, or the distance along the
  line); each strip's part
  of the faces then gets a traction uniform for the force and linear about
  its centroid for the moment. Force and moment are kept exactly on any
  mesh; strips finer than the mesh are taken together with their neighbors.
  A line none of whose strips has a face carries nothing: one blade can be
  analysed alone.

A topology optimisation refuses both in words.

Tests: `tests/solver/loads_along.rs` (a spinning disk's hoop stress and growth
at its hole after Timoshenko and Goodier; the strips' resultants on three meshes
and three strip counts).

## The loads' sum and a solve's memory in advance (mitcad#6149)

- **`Applied`** (`applied.rs`): the force and the moment about the origin that a
  load case applies, in `StaticResult::applied` and
  `StructuralCase::applied`, summed from the nodal loads the solve uses. It is
  equal and opposite to the reactions' sum of a body in balance. A nonlinear
  step's moment is about the displaced nodes with large displacements; with
  contacts and bolts it is the loads' alone; a mode's shape has none. The
  results file keeps it (`store`, `VERSION` 13).
- **`SystemEstimate`** (`memory_estimate.rs`): the unknowns and the memory of a
  solve from a number of elements, before there is a mesh. The solve itself
  decides by its own mesh.

Tests: `tests/solver/applied_loads.rs`, and beside the code.

## Elastic supports, point masses, liquids and loads on a part of a face (mitcad#6151)

- **Elastic support** (`SupportKind::Elastic`, `foundation.rs`): a stiffness
  over faces, a total shared by their area or one per area, along the
  integration points' normal or alike in every direction. It is integrated
  consistently over each surface triangle and added to the stiffness of the
  element the triangle belongs to, so the system's pattern, its ties and its
  node bases stay as they are. It counts in the pre-check in the directions
  it has stiffness, and its reaction is the springs' force. In a nonlinear
  analysis its directions are those of the shape as given.
- **Point mass** (`LoadKind::PointMass`, `point_mass.rs`): a mass at a
  point, with moments of inertia about it, carried onto faces by the remote
  load's distributing coupling. Gravity and rotation pull it in every load
  case that has them. In a modal analysis it adds a term of low rank to the
  mass matrix, which would couple all its faces' nodes; the matrix is
  therefore factorised without it and the term put in by the Woodbury
  identity, and the count of modes below a shift is corrected by the small
  matrix' inertia. No node is made and no stiffness added.
- **A part of a face** (`LoadKind::OnPart`, `face_part.rs`): a force or a
  pressure inside plane outlines (`LoadArea`). Each surface triangle that
  lies in the outlines' plane within the tolerance is cut to them exactly
  and the pieces integrated with the quadratic shape functions; the force's
  traction is its size over the area found. An area outside the faces is
  refused.
- **Liquid** (`Liquid`): a pressure ρ g times the depth below a level
  surface, none above it; the gas' pressure on it acts on the whole
  faces, above the surface too. The triangles the surface crosses are cut at it,
  so force and moment are exact on straight-sided triangles.

A topology optimization takes the last two and refuses the first two in
words. Beams and shells take point masses (the model shares them out as
remote forces) and refuse the rest.

Tests: `tests/solver/conditions.rs` (a block on an elastic support on two
meshes, a cantilever with a mass at its tip and a free block with one against
closed formulas, a mass on a turning body, a tank's wall, a force on a round
area on three meshes) and `tests/structure/conditions.rs`.

## Fatigue (mitcad#6150)

`fatigue/`: how long a body lasts when the loads of a solved static analysis
repeat, by the stress life method, at every surface node.

| Step | Method | Source |
|---|---|---|
| Smooth specimen's curve | the material's own points, straight in log cycles and log stress; a steel's estimated from its tensile strength `Sut`: `f Sut` at 10³ cycles, the endurance limit `0.5 Sut` (at most 700 MPa) at 10⁶ | Shigley's Mechanical Engineering Design, 11th edition, Eqs. 6-10 to 6-15 and Fig. 6-23 |
| Part's curve | the endurance limit times the factors for the surface finish (Eq. 6-18, Table 6-2), the size (Eqs. 6-19, 6-20), the kind of loading (Eq. 6-25) and the reliability (`1 - 0.08 z`); the line to 10³ cycles drawn again (Eq. 6-17). A twist read by its principal stress starts from 0.67 `Sut` (Eq. 6-58), and its mean counts against that | the same, chapter 6 |
| Notch that is not modelled | divides the whole curve, and raises the mean stress | more careful than dividing the endurance limit alone |
| Stress counted | the von Mises stress, or the highest and the lowest principal stress, the more harmful of them; between two load cases half the difference and half the sum of the tensors. A mean von Mises stress counts whole where the mean normal stress pulls and in a pure twist, by the pull's share of the pressure where it presses | problem 6-20 for the twist; between twist and pressure our own line |
| Mean stress | Goodman (Eq. 6-41), Gerber (Eq. 6-48), Soderberg, or none; a mean compression is no help | the same, chapter 6 |
| Load history | rainflow counting: section 5.4.4 for one pass, 5.4.5 for a history that repeats | ASTM E1049-85 |
| Several loads | the shares of the life add up (Miner's rule) | Miner 1945 |
| Load that stays on | the whole load case is multiplied; between a case with it and the others and a case with it alone the amplitude is half the difference | |
| Loads that take turns | the highest stress of one with the lowest of another is a cycle, as often as both come, and takes the place of the two's own; the furthest apart first | ASME III NB-3222.4(e)(5) |
| Cycles under the endurance limit | harmless where every cycle of the node is under it; where one is over it the line goes on under the limit, from `N ~ S^-k` over it to `N ~ S^-(2k-1)` | Haibach, *Betriebsfestigkeit*; Zenner and Poeting, ICF10 paper 717 |

- Textbooks differ on a part that is pulled and pushed. Shigley, followed here,
  has the bent part's strength at 10³ cycles and 0.85 of its endurance limit;
  Iowa State University's ME 325 (lecture 24) has 0.75 `Sut` and 0.70, about
  17 % less over the whole line. The results of such a study say so.
- The 10th and the 11th edition give different constants for the finish
  factor. The lower of the two factors is taken.
- `evaluate(mesh, solution, bodies, events, settings, cancel)` gives the
  damage, the safety factor on the loads and the largest fully reversed stress
  by node (`FatigueField`), and each body's worst node with what each event
  does there. Nodes inside a body are left out: a crack starts at the surface.
- The safety factor is what every load may be multiplied by until the cycles
  asked for use the part up (at most 100), found on the damage itself, so that
  it holds for several events and any mean stress.
- **Limits**: metals, many cycles, elastic stresses. Not in it: lives under a
  thousand cycles, stresses over the yield strength, welds, plastics, printed
  parts, corrosion, heat, crack growth, and stresses whose directions turn out
  of step (critical planes). Steel parts under cycles of unlike sizes have
  failed at a damage of about 0.3 on the average (Zenner and Poeting), not 1. A
  stress peak at a sharp inner corner grows with the mesh and is not real.

Tests: `src/fatigue/tests.rs` (the book's worked examples, each mean stress
line by hand, the standard's own rainflow examples, small cycles beside large
ones, events that take turns, the notch, stresses that turn between two cases).

## The voxel solver's speed (mitcad#6549, mitcad#6868)

A topology optimisation and an infill search solve the voxel grid once or
more per design, each solve many products of the grid's stiffness with a
vector. The equations, tolerances and stopping rules are those above; the
products are exact up to rounding, and the smoother only decides how many
iterations the solver needs to its tolerance.

- **Products** (`topology/operator.rs`): voxel by voxel along the grid's
  lines, each voxel's 24 displacements read once and its forces added to its
  nodes. Before, each node gathered the displacements of all its voxels, so
  each voxel was read eight times.
- **The reference voxel in its corners' sign patterns** (`hex::HexModes`,
  `hex::VoxelLine`): the cube and its isotropic material mirror onto
  themselves across three planes, so in the eight patterns of signs its
  24×24 matrix falls apart into eight 3×3 blocks. A product takes 72
  multiplications a voxel instead of 576, a whole line of voxels at a time;
  the sums across Y and Z are the nodes', made once for the two voxels
  beside each. The voxels' energies come the same way. Only for a cube of an
  isotropic material: another element needs its full matrix.
- **The coarse matrices** (`multigrid`): `Wᵀ M W` axis by axis, each corner
  of a child voxel being a coarse corner or midway between two. A voxel with
  held corners keeps the matrix of its supports for the next voxel held
  alike (in a flat model that slides on its face, every voxel).
- **The smoother**: the fourth-kind Chebyshev polynomial of degree two costs
  the products of two damped Jacobi sweeps and takes half as much again off
  the smooth errors (its slope at 0 is `4/λ`, theirs `8/(3λ)`), so the solver
  needs fewer iterations.
- **From design to design** (`Hierarchy::following`): the power iterations
  for `λ` go on from the last design's vectors, five instead of fifteen.
- **The first guess** (`Hierarchy::start`, mitcad#6868): of all combinations
  of the last three designs' solutions, the one nearest to the new design's
  in the energy norm (Fischer 1998), for three products. The last solution
  alone is one of them, so the guess is never farther away; when the designs
  change evenly it is much nearer.
- **As few levels as needed** (`halvings_to_factor`, mitcad#6868): the grid is
  halved until a level's Cholesky factor costs no more than some eight
  V-cycles on the finest one. Its exact solution is at least as good a
  correction as more levels below it. The levels left out were also bad ones:
  once a long body's short axes have run out, only its length is halved, and
  the voxels grow longer in the direction they are coupled least.
- **Registers** (`topology/wide.rs`, mitcad#6868): the products, the energies
  and the band's factor and solutions are compiled a second time for AVX,
  used where the processor has it. The operations and their order are the
  same, and so are the results, to the bit.
- **Between the levels**: the residual and the correction go a line of nodes
  at a time, an axis after the other.
- **The density filter** (`design`): a line of voxels at a time, one offset
  after the other. The optimality criteria's bisection asks for the volume
  of some thirty candidates per iteration: with the filter alone (no
  projection, milling or overhang) the volume is linear in the variables and
  follows from its sensitivities, else each candidate is filtered.
- **Threads**: only as many as have enough to do (`NODES_PER_THREAD`,
  `WEIGHTS_PER_THREAD`, `MATRICES_PER_THREAD`). Each worker owns whole lines
  of nodes and adds only to them, so the results are the same to the bit
  with any number.
- **Debug builds** compile this crate at `opt-level = 3`
  (`core/Cargo.toml`), with its overflow checks and debug assertions.

Tests: `src/topology/operator.rs` (both products and the energies against the
voxels' sums written out; the same bits with one thread and with several, on a
flat grid and a deep one), `src/topology/multigrid.rs` (each coarse level is the
finer one between the interpolation and its transpose, with four kinds of
supports side by side; the V-cycle is symmetric and positive; the first guess
nearer than the last solution), `src/topology/band.rs` (a banded system with an
unknown nothing holds), both that and the products the same to the bit in plain
and in wide registers, `src/topology/tests.rs` (the filter against each voxel's
weighted mean, void and preserved voxels among them, and the same with several
threads; the linear volume).

## Vibration (mitcad#6433)

`modal/vibration.rs`: how strongly held bodies shake over a range of
frequencies, by loads that swing or by their supports, and under a random
shaking of the supports.

| Step | Method | Source |
|---|---|---|
| Response | the sum of the modes, each with its own share of critical damping: `U = Σ φ (φᵀF) / (ω_r² − ω² + 2iζωω_r)` | Craig and Kurdila, *Fundamentals of Structural Dynamics*, 2nd edition, chapters 10 and 11 |
| Modes | all up to twice the highest frequency (`MODE_REACH`), by the modal analysis' own solver | |
| Modes left out | the undamped response of what is left of the forces, `Σ ω²ʲ (K⁻¹M)ʲ K⁻¹F` without the computed modes, three terms (`REST_TERMS`); it converges since those modes are above twice the frequency | mode acceleration, the same, chapter 11 |
| Shaken supports | the bodies move against them under `−M d a`; displacement and speed are turned into the acceleration at each frequency | the same, chapter 11 |
| Frequencies | 60 even by their ratio, the natural frequencies and points on both sides of each, by shares of its damping | |
| Largest stress of a period | the von Mises stress as the size of a vector of six parts that swings: `½(a·a + b·b) + √(¼(a·a − b·b)² + (a·b)²)` | |
| Random shaking | the covariance of the modes' factors, integrated over the spectrum with five Gauss points between the sweep's frequencies; the RMS von Mises stress from it | Segalman et al., *An Efficient Method for Calculating RMS von Mises Stress in a Random Vibration Environment*, SAND98-0260 |

- `solve_vibration(problem, settings, solver, control)` keeps the modes and the
  terms of the rest, the largest amplitudes at each frequency, and by node over
  the range. `place`, `swing`, `stress_at`, `amplitudes` and `random_place` give
  any place or frequency from them without another solve.
- The displacement is relative to the shaken supports, the acceleration absolute.
- **Our own code on our own modes**, not the harmonic solver of an open finite
  element program we read beside it: that one solves the whole damped system at
  each frequency, without modes, shaken supports or random shaking, and would
  need the mesh, the materials and the results translated to its model and
  back. The mesh, the supports, the contacts, Cancel and the results file are
  here already. A direct solve of the damped equations is kept as the check in
  the tests.
- **Limits**: linear, with bonded contacts; every support moves alike; the
  steady state of each frequency; damping by mode, not by material or place.

Tests: `tests/solver/vibration.rs` (an oscillator's size and phase, its shaken
support, a cantilever shaken at its wall against Euler-Bernoulli's beam, Miles'
equation, the results file), `src/modal/vibration/tests.rs` (the modes against
the direct solve with Rayleigh damping).

## A large study on several cores (mitcad#6544)

A static study of 652 035 unknowns took minutes, and after the meshing one
core did nearly all of the work on the CPU.

- **The smoother** (`smoother`): the multigrid's Gauss–Seidel sweeps went over
  the rows in the matrix' order, each waiting for the one before. They go over
  the nodes now, a node's components solved together with the exact inverse of
  their own part of the matrix, color after color: the nodes of a color are
  not coupled and are done side by side. The backward sweep takes the colors
  in the opposite order, so the cycle stays symmetric.
- **Less to read** (`smoother`): on several cores the memory's speed limits
  the solve. The smoother keeps its own copy of the matrix, the nodes color
  after color and a dense piece for each neighbour, in single precision: under
  half of the bytes. The forward sweep starts at zero, so it also gives the
  residual, which was a product of its own. Conjugate gradients solve the
  matrix itself in double precision, to the same residual as before.
- **The products** (`parallel`): the matrix times a vector, the cycle's
  residuals and transfers and the set-up's products (`A P`, `Pᵀ A P`) share
  their rows among the threads by stored entries: at most eight threads, one
  for a small matrix. A row depends on itself alone, so the result is the same
  to the bit on any number of threads.
- **One pool for a solve** (`parallel::in_pool`, mitcad#7015): the conjugate
  gradients of a large system run in a pool of threads that lasts from the
  first iteration to the last. Every color of every sweep is shared among the
  threads, thousands of times in a solve and for a millisecond or less each
  time. Threads used to be started for each of them, and each share waited
  until all of them had been given a core; on a busy machine that wait came
  again for every color. In the pool a part that no other thread has taken is
  done by the one that waits for it. The parts, and so the result, are the
  same. The hierarchy's set-up, a few long products, still starts its own.
- **The direct solver's ordering** (`solver::order_by_blocks`): a node's
  components have one pattern and are ordered as one, on a graph of about a
  ninth of the entries. It is made for every study, also for one that the
  iterative solver then takes, as the factor's size decides between the two.
- **The assembly** (`analysis`): the place of two nodes' nine entries in the
  matrix is looked up once for the nine.

- **One matrix** (`Amg::matrix`): the hierarchy's finest level is the system's
  matrix, which the solver reads there too, and a column takes four bytes.
  With a second copy and eight bytes a solid body's solve held 53 to 59 bytes
  for each stored entry, and 61 to 67 with the smoothers, where the memory
  estimate counts 40. It holds 35 to 40 now (counted on blocks and plates of
  8 820 to 70 644 unknowns), so the estimate stays and is true.

The GPU backend's cycle did not change. `MITCAD_SOLVE_STAGES=1` prints how
long each stage of a study's solve took
(`core/model/src/simulation/stage_times.rs`).

## A solve's preparation and the computer's memory (mitcad#7364)

A reported solve on Windows ended with the program, without a word, some ten
seconds into its solver's preparation, the window no longer answering before
that. Its log does not say what failed. These ways to such an end were in the
code:

- **The copy on a GPU.** wgpu's `create_buffer_init` maps the buffer it
  makes and panics when the memory did not hold it; on the solve's thread
  that ended the program. A refused buffer is an error since mitcad#7295
  ("The choice" above). `mitcad_gpu::Device::filled` writes a buffer in parts
  of 16 MiB, each on the device before the next, so no second copy of the
  system waits on the way. wgpu's own memory budget
  (`memory_budget_thresholds`) stays off: it foretells a refusal from one of
  the device's memories alone, where the allocation would go to another, and
  refused 16 bytes on a graphics card of 8 GB.
- **A GPU in the computer's memory** was given a system whose size had been
  held against the memory allowed without that copy ("The choice" above).
- **The set-up's products** were put together from the threads' parts: in
  memory twice, the parts grown to up to twice their size. Their entries are
  counted first and written where they stay (`amg::Rect::matmul`), the same
  to the bit.
- **The assembly** made the matrix of any mesh before its size was looked
  at. `solver::check_size` refuses by the pattern's size what neither solver
  could hold.
- **An allocation the system refuses** ends a Rust program. The arrays with a
  number for each entry of the matrix or the factor are asked for first
  (`memory`), and the analysis ends with `FeaError::NoMemory`. A convergence
  that has solved a mesh before keeps its results, as when a finer mesh is
  too large.

`Control::with_notes` tells what is known of each system as soon as it is
(`SystemNote`: the mesh assembled, the method with its memory and the memory
allowed, the device with the bytes held and copied, before the copy is made).
The application writes them into its session log, so that a report of such an
end says how far it came.

Tests: `compute`'s and `memory`'s own, `a_buffer_filled_in_parts_holds_its_contents`
(`tests/solver/gpu_backend.rs`), `cancel_and_memory_limit`
(`tests/solver/static_analysis.rs`); on the reported design
`cli.simulation_solver_preparation_reported` and, twice a day,
`cli.simulation_solver_preparation_first_mesh` (with the iterative solver, whose
preparation the report names; the study's own choice takes the direct one there
since mitcad#8150) and
`tools/ui-simulate-solver-preparation-reported-test.sh`.

## A nonlinear study on several cores (mitcad#7009)

A nonlinear analysis builds and solves a system of its own in every iteration
of every increment, and one core did all of it.

- **The elements** (`nonlinear`, `Run::evaluate`): their forces, stiffnesses
  and plastic states are calculated side by side, a batch of 128 elements a
  thread at a time (at most eight threads, one for fewer than 256 elements).
  The nodes' forces are then summed in the elements' order, and the
  stiffnesses go into the tangent with each thread adding to rows of its own,
  element after element. Every sum has its terms in the order it had, so the
  results are the same to the bit on any number of threads. An entry beside
  the last one is found without a search.
- **The pattern** (`solver::Plan`): the choice of the solver and the direct
  solver's ordering and symbolic analysis depend on where the tangent has
  entries, not on their values. They are made in the first iteration and kept
  to the last one. Contacts that open and slide change the pattern, so with
  them each iteration still makes its own.
- **Where the time goes:** each increment tells how long its elements and its
  linear solver took (`IncrementEnd::elements`, `solver`), which
  `MITCAD_SOLVE_STAGES=1` prints, with the reason when it was given up.

The factorisation shares its supernodes among the cores since mitcad#7082
([The sparse direct solver](#the-sparse-direct-solver-mitcad3331)): it had been most
of the time of a plastic lattice's load steps. A kept step's strains, stresses
and plastic strains are calculated side by side too (`Run::fields`), as are the
products of a large matrix (`CsrMatrix::mul`) and the contact rows' answers
(`contact_reduction`), each the same to the bit on any number of threads. Tests:
`src/nonlinear_tests.rs` (the forces and the tangent with one, two, three and
eight threads), `src/parallel.rs`.

Tests: `src/smoother.rs`, `src/parallel.rs`, `src/solver.rs` (the blocks'
ordering), `tests/analysis/multigrid.rs` (a bent plate solved the
same every time, and as the direct solver solves it; a solve in its pool
stopped by Cancel).

## Impact (mitcad#6432)

`impact/`: bodies that fall on a hard floor, are struck by a hard ball or fly
into each other, solved in time with their inertia. `solve_impact` takes an
`ImpactProblem` (the mesh, the materials with what each body does past its
elastic limit, the speeds, gravity, the floor, the ball, supports, contacts);
`estimate_impact` tells the steps and the time it will take before it starts.

| Part | Method | Source |
|---|---|---|
| Elements | each quadratic tetrahedron cut into eight linear ones through its own ten nodes, so that the results are on the study's mesh; the volume change averaged at the nodes, in rate form | Bonet and Burton, Commun. Numer. Meth. Engng 14, 1998 |
| Time | central differences with the masses at the nodes; the step 0.9 of what the fastest element allows | Belytschko, Liu, Moran and Elkhodary, *Nonlinear Finite Elements for Continua and Structures*, 2014, box 6.1 and section 6.3 |
| Large motion | the strain increment at the middle of the step, the stress turned with it | Hughes and Winget, IJNME 15, 1980 |
| Yielding | von Mises, the hardening laws of the nonlinear analysis | `plasticity.rs` |
| Speed of straining | only when given: the yield stress times `1 + C ln(rate / reference)` | Johnson and Cook, 1983 |
| Breaking | only when the strain at break is given: the plastic strain over it added up, none counted where the pressure is above a third of the von Mises stress; a piece that reaches 1 carries nothing more | Johnson and Cook, 1985; Bao and Wierzbicki, 2005 |
| Waves | a viscosity of 0.06 and 1.5 against compression keeps their fronts smooth | von Neumann and Richtmyer, 1950 |
| Floor | a node that would pass it lands on it; friction takes at most its coefficient times that change of speed | Hughes, Taylor, Sackman, Curnier and Kanoknukulchai, 1976 |
| Ball, other bodies | pushed apart in proportion to how deep they are in each other, the stiffness from the masses and the step, so that contact never shortens the step; friction between bodies by a regularised return map, none on the ball | Wriggers, *Computational Contact Mechanics*, 2006; the stiffness is described below |
| Stress shown | at a kept moment the mean of the pieces around a node by their volumes; the highest of the whole time is the most stressed piece's, as the mean of pieces pulled in different ways can lie below the yield stress where all of them yield | |
| Bonded faces | the finer side's nodes move with the other side's triangles and give them their mass | |

**The contact's stiffness** follows from the masses and the step: a node of
mass `m` that is a depth `d` inside is pushed out with the force
`s m d / Δt²`, `Δt` being the step. Between bodies `d` leaves out the depth
that the meshes already had in each other at the start, as far as it is still
there. A heavier node or a shorter step makes the contact stiffer, and as `s`
is at most a fixed share of what the step can carry, contact never shortens
the step. Between bodies `s` is 0.3, half of it for the nodes of either side
on the other's triangles, and less where many nodes press on one triangle,
whose own nodes' masses must carry them all. On the ball `s` is 0.15, times
the ball's mass over that of the nodes inside it when the ball is the
lighter. Against sliding, a contact between bodies with friction has half the
stiffness that it has across the faces.

**Decision (mitcad#6432):** the solver is code of this crate. An existing one
with the same method was looked at on 22.12.2026 and not taken in: it would
bring a finite element library, a newer model than the mesher's and materials,
contacts and results of its own beside ours, and its hard walls are flat, so
the ball would still be missing.

**The time solved** is found from the speed, the mass, the materials and the
size (`estimate.rs`) and is an upper bound: the solve ends when nothing has
touched the bodies for as long as they ring and nothing is on its way back to
the floor. `ImpactResults::touching` tells when it was too short.

**Check:** the energies. What their sum misses (`energy_error`) must stay a few
hundredths of the energy there was; the tests hold it at 1 to 2 %.

**Limits of the tests** (`tests/impact/`):

| Case | Against | Limit |
|---|---|---|
| Bar of two bonded halves, whose meshes do not fit, hits a wall | stress `rho c v`; force on the wall; time `2 L / c`; speed back | 3 %; 2 %; 3 %; 4 % |
| Two alike bars collide | force `rho c v A / 2`; time `2 L / c`; speeds exchanged | 3 %; 5 %; 4 % |
| Taylor's copper bar, 227 m/s | length 21.47 mm, foot 7.13 mm in radius (published, see `taylor.rs`) | 2 %; 6 % |
| Block stopped by friction | the way `v^2 / (2 mu g)`; the energy friction took | 3 %; 4 % |
| Any number of threads | the same numbers, bit for bit | none |

**What it does not do:** beams, shells and bolts, a body against itself, two
edges that cross without a node inside the other body, air, heat, cracks finer
than an element, and materials that differ by direction. A wall one element
thick has two layers of linear tetrahedra and bends too stiffly: use at least
two elements through a wall whose bending matters.

## Lines and places over a result's surface (`surface_lines`, mitcad#6728)

What a view draws over a `surface::SurfaceField`: the elements' edges
(`element_edges`), a grid of evenly spaced lines (`grid_lines`: where the
planes x, y and z = every whole multiple of a size cross the surface at rest,
none above 600 planes) and places on the bodies that go with them
(`Carrier::moved`, for the supports' and loads' symbols).

All are found on the field at rest and put on the field as drawn
(`put_lines`): both are `node_field`s of one mesh and share their vertex
numbers, so a line's end is a share of the way along a triangle's side and
there are the same lines at every scale. A place more than 2 % of the bodies'
box off the surface stays where it is. With a section the lines keep the part
behind its plane.

Tests: `src/surface_lines.rs`.

## The lightest shape and the lightest print (mitcad#6645)

The least material that carries the loads with a wanted safety factor and,
when given, within a wanted displacement of the loaded faces:
`topology/lightest.rs` (what the two share: `Wanted`, `Found`, the rounds, the
messages), `topology/growth.rs` (a shape's surface moved by its body's stress),
`topology/stiffen.rs` (what such a step adds to keep the displacement),
`topology/lightest_shape.rs` (`optimise_lightest`, a topology
study's target Lightest) and `topology/infill/lightest.rs`
(`optimise_lightest_infill`, an infill optimisation's).

The least volume under stress limits is Michell's problem ("The limits of
economy of material in frame-structures", Phil. Mag. 8, 1904); its numerical
form with relaxed stresses is Duysinx and Bendsøe's ("Topology optimization of
continuum structures with local stress constraints", Int. J. Numer. Meth.
Engng. 43, 1998). No code of other optimisers is read.

- **A shape's limits** (`topology/local_limits.rs`): the volume of the design
  voxels is the objective, and every voxel corner has a limit of its own in
  every load case, `g = ρ (Λ³ + Λ) ≤ 0` with `Λ` the stress over the allowed
  one less 1. An augmented Lagrangian holds them all with one adjoint solve
  per load case (Senhora, Giraldo-Londoño, Menezes and Paulino, "Topology
  optimization with local stress constraints: a stress aggregation-free
  approach", Struct. Multidisc. Optim. 62, 2020); the method of moving
  asymptotes takes its steps. The loaded nodes' movement is a constraint of
  that method, by its logarithm, with one more adjoint solve per load case. One
  norm of all the stresses, as a minimum safety factor with a target volume has, settles for a pulled bar a quarter to a third too
  heavy: many voxels at four fifths of the limit weigh in it as much as a few
  at all of it. The voxels beside a kept region are held by the stress at
  their centre only, as the body's factor is judged outside them.
- **A shape's members form under a wider filter** (`EARLY_RADIUS`,
  mitcad#7197). By the closed form several thin members side by side weigh as
  much as one that carries what they do together, but more as bodies: each bends
  at its ends and has joints. So at the projection's first two β, 1 and 2 of 16,
  where the members form, the filter has twice the smallest member's radius, with
  which a thin member costs as much as a thicker one. From the third on it has the
  radius itself, which slims what is there; a voxel emptied by then has no slope
  to come back by.
- **A shape's members form by their energy** (`energies`, `halfway`,
  mitcad#7197). A bar held at an end bends there a little, and with a limit for
  every voxel's stress members that only brace it pay for themselves while the
  bars are thick; the steeper projections slim the bars, and the braces stay. So
  at the same first two β each load case's energy has a limit as well, a
  constraint of the method of moving asymptotes by its logarithm: `F·u` over
  `V σ² / E`, what the volume takes up at the allowed stress, is held at the
  square root of the full design space's. The mean stress then lies halfway, as
  the logarithm, between the full space's and the allowed one; bending counts by
  the square of its share, and its peaks stay under the voxels' own limits, which
  still keep members off a sharp inner corner. For one load case the least volume
  for a stiffness and that for a strength have the same shape (Michell's). From
  the third β on the stresses alone decide.
- **β grows when a shape has settled at the one it has** (`formed`,
  mitcad#7197), in the first round: no limit passed by more than 5 % and the
  volume within a hundredth over ten iterations. A steeper projection keeps the
  members there are, so after a count of iterations alone it kept half formed
  ones, which broke in the first body and had the whole shape made thicker. For
  this the first round takes up to twice `max_iterations`. More rounds would not
  help: they start at half the largest β, too steep to lose a member, and an
  analysed body takes as long as some forty iterations.
- **A print's limits**: the P-norm (P = 8) of how much of their strength the
  voxels use in every load case, and that of the loaded nodes' movements: one
  adjoint solve per load case each. Both are scaled by the largest value over
  the norm. The method of moving asymptotes takes the logarithm of each
  constraint, whose slope does not grow with how far it is passed. A step that
  passes a limit shortens the next ones (`Pace`).
- **Stress** (`stress`): at the voxels' eight corners, where a bent member's
  surface lies. The trilinear brick cannot bend, only shear and stretch, so
  the part of its stress that changes through the voxel is raised by what that
  costs a member of `n` voxels (`corner_stress_matrices`): a bent bar's
  highest stress is `M c / I` within a few percent from two voxels on.
- **The body decides** (`search`, `Steering`): after each optimisation the
  caller analyses the design's body. The logarithms of what the voxels and
  the body use of a limit make a point; the next limits lie on the line
  between the nearest design that held and the nearest that did not, or move
  by the ratio while there is one side only, by a factor of 2 at the most. The
  design a search starts from, full or the same everywhere, gives the first
  limits and is no side (`Steering::start`).
- **Onto the limits** (`onto_the_limits`): what a body has over what is wanted
  differs from design to design, so each round's design is made evenly
  thicker or thinner until its body has enough and not too much, by at most
  five analyses: a print between what is wanted and 5 % more (`OVER`), a shape
  so much that it has not fallen apart (one with less than a third of what is
  wanted has, and is taken for a fifth too weak, not made as much thicker at once). A shape's surface is cut from the
  filtered densities at another level (`Pipeline::at_level`; the dilated and
  eroded designs of Wang, Lazarov and Sigmund, "On projection methods,
  convergence and robust formulations in topology optimization", Struct.
  Multidisc. Optim. 43, 2011), which moves it without the voxels' steps; a body
  a tenth weaker than a thinner one has an unlucky mesh, and is taken for as strong
  (`UNLUCKY`); a print's zones keep their shapes and take other densities.
- **Straight and full before the first body** (`straightened`, mitcad#7197). The
  projection asks no more of a voxel once its filtered density is about two thirds,
  so the inside of an optimised design is left anywhere above that. The surface's steps
  change every voxel whose filtered density is neither near 0 nor near 1, so they
  took material from there too, and where it fell under the level a pit opened, with
  two to three times the stress. So each voxel gets as full as the cut shape
  fills it (`Pipeline::refilled`, by `filled_within` of `mitcad-voxel`): 1 inside, 0
  outside, a part of it on the surface, which stays where it was. And a slanted
  member of whole voxels is crooked: off its line by a seventh of a voxel it has 40 %
  more stress in a bar two thick. So the voxels' values are averaged along the member
  they lie in (`slender`), Gaussian with a standard deviation of three voxels. Which
  way a member runs is the way its densities change the least, by their structure
  tensor (Weickert, "Coherence-enhancing diffusion filtering", Int. J. Comput. Vis. 31,
  1999); at joints, corners and small holes, where there is no such way, the mean
  reaches hardly any distance. The steps of the surface are averaged in the same way,
  as a step at one place of a slender member leaves a wave. A search given few
  iterations may stop at a design that comes apart where it is cut. Filled, it has
  lost what lay below the cut, and no level joins it again; so when none of its
  bodies can be analysed, the levels are tried on the design as it was optimised
  (`made_even`).
- **The surface grows by its own stress** (`growth`): a body has a tenth to a
  third more stress than its voxels where a member meets what holds or loads
  it and along rounded edges. A lower limit for all voxels makes the whole
  shape heavier and leaves such a place as it is, so the shape's surface moves
  place by place instead: outwards where the body's own stress is over the
  limit, inwards where it is under it (Mattheck and Burkhardt, "A new method of
  structural shape optimization based on biological growth", Int. J. Fatigue
  12, 1990). Each step goes by the logarithm of what is used, averaged over
  twice the smallest member's radius so that no mesh's noise makes the surface
  wavy, and changes only the voxels about the surface. That average takes a thin
  member's two sides together, and a bar made of voxels is not quite straight:
  off its force's line by `e` it has `1 ± 6 e / t` times its stress on its sides, 40 %
  more for a seventh of a voxel in a bar two thick. So half of what a side's own
  average (`by_side`: the voxels where the filtered densities rise the same way)
  is off the average of all moves that side as well (`OWN_SIDE`), and the bar gets
  straight instead of thicker. A
  step of the surface makes a thin member stronger by more than a thick one, so under three voxels of
  thickness the step goes by the member's volume over its surface
  (`by_thickness`); with one gain for all such members went back and forth. What
  the largest use beside a place is still off adds to every later step there, so that a member
  grows where it is weak and not over its whole length; each step that brings
  the body no nearer to its limits doubles how far round its weak places that
  adds (a place at the design space's edge cannot grow, and a bent member
  gets stronger by its whole depth). At most eleven steps, an analysis each; a
  step after which the body falls apart, or has a fifth less than the best
  before it, is halved. The steps end with a body on the limits that is hardly lighter than
  the last, or with one that holds and one that does not on either side of
  them; then up to three bodies between the two are tried. Thin members give
  way all at once, so there need not be a body just at the limits: when one
  less than 3 % lighter (`AS_LIGHT`) than the lightest that holds does not
  hold, that one is the result, with more than 5 % to spare; but not with 10 %
  or more (`FAR_OVER`), when the lighter one only had an unlucky mesh. Else a
  body still off its limits is made evenly thicker or thinner, by its volume
  (`level_of`) and not by a step of the level: the growth's small changes can leave
  the densities flat beside the surface, and a level meant for a twentieth more
  material gave a fifth. It asks for no more than the volume at the lowest level.
- **The body's surface** (`iso_surface_within` of `mitcad-voxel`) is flush with the
  design space's faces and has no waves of its own. A surface with waves of the
  depth `a` and the length `l` has about `1 + 4 π a / l` times its stress in the
  troughs, so waves a voxel long and a twentieth of one deep give a member half as
  much again. Closed by a layer of empty voxels, and with the tetrahedra's one
  diagonal, a member's edges along a face of the space came out bevelled in teeth on
  one of its sides, and the smoothing made such waves of them. So the space itself
  is cut, on a lattice of half voxels, and its faces close the surface. The smoothing
  keeps the points of the space's flat faces in their planes and those of an edge on
  that edge (`fair_on_faces`): with the points of the sides mixed in, the edges got
  waves again, and a slanted bar two voxels thick up to twice its stress there. The steps
  of a design space's slanted face are not flat (`Cut::flat`) and are smoothed away. The
  coarsening of the triangles and the mesh of the body (`plane_faces`) keep those edges.
  The shape of another target is meshed as one free-form face, also where it has flat
  sides (`body_surface`).
- **A displacement** (`stiffen`) is a matter of the whole shape: a bar bent by
  a twentieth of its thickness has nearly a straight one's stresses, and its
  pulled end moves sideways too. So each step of the surface gets the least
  more with which the loaded faces keep their limit. How they move is measured
  on the body, a vector per load case; how that changes with each voxel comes
  from the voxels, as full as the body fills them (`Pipeline::filled`), by
  three adjoint solves per load case. The step is the one nearest to what the
  stresses ask for, nowhere under it, after which no vector is longer than its
  limit: a convex problem, solved by Newton's method on its dual (Boyd and
  Vandenberghe, "Convex Optimization", 2004). By the vectors and not their
  lengths, as a sideways movement adds by its square and a step by the length's
  slope bends the bar the other way. The stresses take away wherever little is
  used and this gives back where it helps the most, which ends in the same use
  everywhere, as the least material for a stiffness has (Prager and Taylor,
  "Problems of optimal structural design", J. Appl. Mech. 35, 1968).
- **The end:** at most five rounds (`MAX_ROUNDS`). Done when the lightest that
  held has that factor and a print's design had been within a tenth of it as it
  was optimised (`NEAR`), or when a round found nothing lighter than one before
  it. A shape's search also ends, once a design holds, when one hardly lighter
  does not or after 24 bodies (`MOST_BODIES`), whose meshing and analysis take
  nearly all of its time. The lightest design that held is the result
  (`Lightest::best`), else the one nearest to holding, which never says that it holds.
- **A shape** starts from the full design space, whose own body is asked when
  the voxels say that it does not hold: when that does not either, the search
  stops with the factor or the displacement it reaches (`too_weak`). A round
  after the first goes on from its design and its multipliers, from half the
  largest β.
- **A print** is looked for with each wall loop count of the range. The print
  of the lowest infill that already holds is its lightest; when the highest
  does not hold, the count does not. Between them the lightest infill of one
  density is found by a few analyses, the logarithms of the density and of
  the factor taken as a line. From there the zones: at every voxel's
  corners, the shell's too, the study's own formulas (`printed`) say how much
  of the material's, a level section's and the layer adhesion's strength is
  used, with their slopes by the infill's density. The levels are those that
  add the least mass while every voxel takes the level at or above what it
  needs, by dynamic programming (R. Bellman, "On the approximation of curves
  by line segments using dynamic programming", Comm. ACM 4, 1961); a piece
  smaller than the smallest member grows instead of being left out. Then the
  zones are analysed as printed on the part's mesh, and the same rounds
  decide. The voxels are wrong by another ratio at every place (at a clamped
  edge they show nearly twice the print's stress, between its ends about the
  same), so after each analysis every voxel's use of its strength is
  multiplied by the print's own there over the voxel's (`Count::fit`), after
  the first time by the mean of the new ratio and the last one. The count with the lightest whole part is taken, its shell included;
  one that is no lighter even with the lowest infill is not tried. A count
  takes up to some forty analyses. What they share is found once
  (mitcad#7781): each element's shell, which follows the walls, the skins and
  the build direction (`printed::PrintShell`, kept by the caller), and where the
  zones are while only their densities change (`ZonePlaces`).
- **Buckling** is the caller's: the model runs `solve_buckling` on the body
  that became the result. It is not a constraint of the optimisation.
- **A design that has not settled** when its iterations end says so
  (`NOT_SETTLED`), with every target. A shape with 5 % or more to spare of
  every limit has not (`SLACK`), however little it changes.
- **Cancel** is asked for between the solves and inside them. A design that
  held stays the result, marked `LightestEnd::Stopped`.
- **What it is not:** a proof. It follows the slopes and finds a light
  structure, not the lightest there is, on a linear analysis.
- **Results file** version 18: the search at the end of the topology's and of
  the infill optimisation's part.

Tests: the ctests `core.fea.lightest.*`
([`core/model-tests/lightest`](../model-tests/README.md), a crate above the
model, whose solve makes the bodies): a pulled bar takes `F L / σ`, within 3 %
under and 15 % over, and twice that for twice the load; a force beside a wall
at most 25 % over Michell's `2 F L / σ`, with bars thin beside their length as
his are (two voxels thick and 34 long: clamped at the wall they also bend, by
`1.5 t / l` of their stress there, so short thick ones weigh more; what these
voxels can reach is worked out in the test, about 16 % over) and a pad no higher than one bar cut across, as the
closed form is of a force at a point; the ratio, the body's members and what the
voxels had at each β are in the output of `core.fea.lightest.bracket`, and a
picture of the voxels at the end of each β when it fails; a displacement
`F L² / (E δ)`; the bodies of a cantilever, an L-shaped bracket and a part with
two load cases have the wanted factor and at most a tenth more; a space too
weak, a cancelled search and one out of rounds say so; bent bars 2, 3, 4 and 8
voxels thick show `M c / I`; a bent print is no heavier than the lightest
uniform infill that holds, found by halving, and denser at its root; a pull
across the layers is decided by their adhesion. In `src/topology/` the
local limits' derivatives against differences, the bringing onto the limits, the
surface's growth, the soft inside filled and slanted members straightened (`slender`),
a body for a design that comes apart where it is cut,
the least more that keeps a displacement and its derivatives against
differences, the steering, the choice of the result, the levels, the voxels' fit to
the print, and the strengths' slopes against differences.
