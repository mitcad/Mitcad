# mitcad-flow

The flow of air, water or another fluid around still bodies (mitcad#6076,
External Flow in the app): drag, lift, side force and the
flow, by a lattice Boltzmann solver on cells, on the CPU or the GPU. No
meshing, no OCCT, no kernel and no model types: bodies come in as closed
triangle surfaces.

## What it does

- `problem`: the bodies, the wind and the fluid, refused in words when they
  cannot be solved, and the tunnel laid around them: four boxes of cells, each
  with half the cell size of the one around it.
- `cuts`: which cells lie inside the bodies, and where the links between cells
  cross their surface. A plate thinner than a cell still stops the air on both
  of its sides. A cell whose middle lies on a face is body.
- `lattice`, `collide`: 27 directions a cell and the cumulant collision of
  Geier, Schoenherr, Pasquali and Krafczyk (2015), its third-order rates those
  of Pasquali, Geier and Krafczyk (2020). The populations are kept once, not
  twice.
- `tank`, `cpu`, `gpu`: the boxes, their seams and outer sides, stepped on the
  CPU's cores or by compute shaders. Both do the same steps. Ghosts only pass
  on what they hold, and every processor and number of threads gives the same
  numbers.
- `lanes`: the CPU collides eight cells at once in the processor's vector
  registers, named in the code: AVX where the processor has it, else SSE, NEON
  on ARM. The flow is the same to the last bit on each. The compiler is not left
  to find the registers: without link-time optimisation (the Debug build, the
  tests) it kept the cells in memory and stepped only some 0.5 million cells a
  second on a core (mitcad#6588). The heat of a cooling solve is stepped by
  eights too, in the same order of sums as a cell alone (mitcad#7178).
- `memory`: the memory the computer has available, on Linux (`MemAvailable`),
  Windows (the physical memory available, at most what the system can still
  commit) and macOS (the free and inactive pages, fewer under memory pressure).
  A solve that needs more is refused; the finite element studies take their
  limit from it too (`mitcad-model`'s `solver_memory`: half). A system that does
  not say counts as 8 GiB (`solve::MEMORY`).
- `forces`: the force over windows of ten body lengths of the wind's travel.
  The first 30 lengths are dropped; a solve ends when two windows agree within
  1 %, usually at the latest after 60 lengths. Of a wake that sheds evenly the windows
  cut the swings anywhere, so their means across the wind may differ by what
  that makes. The force told is the mean of the windows that agree. A solve
  does not end while the swing across the wind still grows, nor before it can
  tell how often the wake sheds: up to 90 lengths, enough for a Strouhal number
  of 0.05. What stays untold is said (`results::SWINGS`). Beside the means goes the
  largest force across the wind at a moment (`Summary::across`): a round bar's lift
  at a Reynolds number of 100 has a mean of zero and swings by a quarter of the
  drag.
- The start: the wind everywhere, and right behind the bodies half as much to
  the side and up besides (`problem::stirred`). An even start holds itself around
  a body that is even about the wind: a long round bar at a Reynolds number of
  100 was told a drag 15 % too low and no shedding.
- `solve`: all of it, with cancel (which keeps what there is), progress and the
  flow so far (after a second, then every five seconds or more, so that at most
  a tenth of the time goes to it).
- `results`, `surface`, `slice`, `lines`, `vortices`: what is drawn. `lines`
  follows any velocity, not only this solver's.
- `store`, `vtk`: the results' file (16 bits a value; above 16 million cells the
  finest box keeps the mean of eight) and files for ParaView.

## What the drag is worth

The cells are far coarser than the thin layer of air at the surface of a car or
a helmet, and no turbulence model stands in for it. A result is `checked` when
the Reynolds number is at most the square of the cells across the body (the
layer is then resolved) and lies from 20 to 100, the range of the cases below
that every check runs: there the drag is held within 2.5 to 10 % of the published
one. The benchmarks above 100 have not run; when they have, `CHECKED` follows
them. Outside the range the flow's pictures are shown and the drag can be far off,
and nothing shows yet that the difference between two shapes is right.

Nor is it `checked` when the cells do not resolve every body (`thin`): one under 8
cells across its own middle dimension, or with walls under 5 cells over more
than a twentieth of its surface (closed hollows aside). A bar's drag is 1 % off
on 4.9 cells and 10 % low on 2.9; a ball's is 27 % too high on 2 cells and 30 to
75 % on 1.4, with a side force that is not there.

The Reynolds number and the cells across count along the body's middle
dimension; the drag coefficient is on the area the wind sees.

## Cases

In every check (`core.flow`), on few cells and with wide limits:

| Case | Published | Held to |
|---|---|---|
| Shear wave carried along | its viscosity | 0.3 %, 32 cells |
| Between a still and a sliding wall, without and with a finer box | exact | 0.05 % and 0.5 % of the wall's speed |
| Force against the momentum the air loses | exact | 1 % |
| Bar in a very slow slanted flow that also turns (Lamb, art. 343) | exact drag, lift and torque | 1 %, 3 % and 1.5 %, 16 cells |
| Bar near a ground that goes with the wind (Wannier 1950) | exact drag, no lift, no torque | 1.5 %, 3 % and 1 % of the drag, 12 cells |
| Rod in a channel, Re 20 (Schaefer, Turek 1996) | drag 5.5795 | 2.5 %, 10 cells |
| Sphere, Re 100 (Johnson, Patel 1999) | drag 1.08, wake 0.88 diameters | 8 % and 20 %, 24 cells |
| Long bar across the wind, Re 100, the product's start and lengths (arXiv 1901.08766, table 2) | drag 1.33 to 1.34, lift ±0.28 to ±0.37, shedding 0.163 to 0.169 | drag 1.33 to 1.65 between walls 5 widths away, lift ±0.25 to ±0.42, shedding 10 %; 10 cells |

A whole study in three dimensions whose flow sheds is `cli.simulation_airflow_sheds`
(mitcad#7318): a bar five times as long as wide with free, flat ends across the
wind at a Reynolds number of 200, on 10 cells. No published number was found for
that length, so its shedding is held between that of a bar as long as wide
(0.127, Inoue and Sakuragi 2008, and 0.143, arXiv 2111.07356, at 300) and of an
endless one (0.197 at 200, Williamson 1989): 0.12 to 0.20.

With `MITCAD_FLOW_BENCHMARKS` set to `all` or to a name, at the sizes a study
uses. Each prints all its rows, then fails when one is outside its aim:

| Name | Case | Published | Held to |
|---|---|---|---|
| `cavity` | Sliding lid, Re 100, 400, 1000, 128 cells | Ghia, Ghia, Shin 1982 | 1 % of the lid's speed |
| `cylinder` | Rod in a channel, Re 20 and 100, 40 cells | drag 5.5795; highest drag 3.22 to 3.24, shedding 0.30 | 1 %; 3 %, 2 % |
| `sphere` | Sphere, Re 100, 250, 300, 64 cells | drag 1.08, 0.70, 0.656; shedding 0.134 to 0.139 | 5 % |
| `sphere-fast` | Sphere, Re 1000, 3000, 10,000, 100 cells | drag at 1000 0.451 to 0.534; the others Morrison's fit | at 1000 in the range; the others written down |
| `plates` | Low plates, aspect 1, 2, 4, Re 300 | Taira, Colonius 2009, figure 7 | written down; at 10° the lift at most 5 % above Helmbold's |
| `car` | Car body with a 25° back | drag 0.285 (Ahmed, Ramm, Faltin 1984) | not expected; written down |

One case, here `sphere`:

```sh
MITCAD_FLOW_BENCHMARKS=sphere cargo test --locked --manifest-path core/Cargo.toml -p mitcad-flow --test flow -- benchmarks:: --nocapture
```

`cavity` and `cylinder` run on one of the CPU's cores; the others run on the GPU
when there is one, and say on which device. A flow the solver gives up on fails
its case too, after the case's other flows.

The published lift and drag of `plates` are only drawn in a figure. So its lift
rows tell how far the lift is from Helmbold's for a wing without friction, and
its drag rows tell the value alone.

**The deviations found belong here once the benchmarks have run; none has run
yet.**

## The GPU

The ctest `core.flow_gpu` steps a sphere over the ground on both backends and
holds the GPU's drag within 0.5 % of the CPU's. It runs where a Vulkan driver is
there, an emulation too, and says when it is skipped (`core/fea/gpu-check.cmake`).
An Intel GPU on Windows whose Vulkan driver would end the program is opened over
DX12 (mitcad#7746, `core/fea/README.md` "Phase 8").

## Limits

The air has one density (refused above 0.3 times the speed of sound). The bodies
stand still and stiff in a steady wind, their surfaces are smooth, the oncoming
air has no turbulence. Walls and gaps under two or three cells are not seen as
they are. A wing's lift and stall at flying speeds belong to an aircraft study.

## Cooling: bodies that warm the air

The temperatures of bodies in still or moving air (mitcad#6431), on the same
boxes and the same air as above.

- `cooling`: the bodies with their conductivity, emissivity and heat, the fans
  and vents, the surrounding air, refused in words, and the room laid around
  them. Without a wind the boxes stand along the way warm air rises.
- `heat`, `heat_cpu`, `gpu/warm.rs`: a temperature a cell, in the air and in the
  bodies, stepped beside the flow by finite volumes (the hybrid way of Lallemand
  and Luo 2003): what the air carries with Koren's limiter, what is conducted by
  the resistances of the half cells in series (Patankar 1980), and at the seams
  of the boxes the finer side's heat on both sides (Berger and Colella 1989).
  Warm air is lifted by its warmth over the surrounding air's temperature in
  kelvins; its density is otherwise one.
- `sight`: which cell faces belong to which face of a body, and how much of the
  surroundings each sees, by 64 rays. It radiates that share.
- `openings`: a fan's face pushes the air by the pressure of its curve at the
  flow it has; a vent's takes the pressure a plate with that open share takes
  (Idelchik's thin perforated plate).
- `cooling_solve`: bodies hold no heat of their own, as only the end is asked.
  Every tenth of a length each is moved to where its heat is in balance. A solve
  ends when the temperatures of three windows in a row differ by less than 0.5 %
  of the warmth from one to the next (at a swing's turning point two agree),
  what may still come is under 1 %, and the heat given is within 1 % of the heat
  made; at the latest after 160 lengths, which is said. Air faster than the steps
  are for is stepped again with shorter ones. A cancel ends it in every stage;
  while the cells are laid out it is looked at between the bodies, every few
  thousand of their triangles, at each plane of cells and while the surface's
  view is found; then while the device opens and its first state is filled, on
  the CPU at each plane of the air; and then by the device within a batch of
  steps, as in an airflow. From eight lengths on it keeps what the last balance
  found.
- `cooling_results`, `cooling_store`, `vtk`: temperatures of bodies, faces, air
  and planes, heat through each face with its transfer coefficient, what fans and
  vents pass, the results' file and files for ParaView.

This is the solver of this crate with heat in it, not a second one: a study has
one grid, one results path and one set of pictures.

**No temperature is `checked` yet.** `cooling::MEASURED` is the range of Rayleigh
numbers over the bodies' height in which measured heat sinks were met. It is
empty until the benchmarks below have run; with them come their deviations here
and the range there. It will hold for still air only: the one measured heat sink
with a fan below fills its duct, which tells nothing of one in the open, so a
result with a fan, a vent or a wind stays unchecked.

In every check (`core.flow`), on few cells and with wide limits:

| Case | Published | Held to |
|---|---|---|
| Conduction through a badly conducting slab in still air | exact | 0.1 % of the sides' difference |
| Heat from a body through a finer box to a wall | exact: none lost | 1 % |
| Cavity with a warm and a cold side, Ra 1e4 (de Vahl Davis 1983) | Nusselt 2.243 | 1 %, 40 cells |
| Fan and vent in a channel | their curves' crossing | 2 % of the speed |
| Small heat sink in still air, whole solve | the heat made in it | 1 % |
| Case with a fan and a vent, whole solve | the fan's curve and the vent's loss | 10 % |

`core.flow_gpu` steps the heat on both backends and holds the GPU to the CPU.

With `MITCAD_FLOW_BENCHMARKS` set to `all` or to a name:

| Name | Case | Published | Held to |
|---|---|---|---|
| `warm-cavity` | Cavity at Ra 1e3 to 1e6 and at 1e5 with a conducting body (House, Beckermann, Smith 1990), 128 cells | 1.118, 2.243, 4.519, 8.800; 4.626, 4.506, 4.322 | 2 % |
| `warm-plate` | Plate in a wind, 400 cells | Pohlhausen | 4 % |
| `heat-sinks` | Five upright plate-fin heat sinks of 180 x 250 mm, 25, 75, 125 W | measured by Yazicioglu (2005), read off a figure to about 1 °C | written down |
| `heat-sink-grids` | One of them on cells of 4.24, 3 and 2.12 mm | 75.5 °C | finer cells change it less each time |
| `ducted-heat-sink` | Half of a 154 x 254 mm heat sink with 44 fins that fills its duct, a fan blowing, the air between the fins at Reynolds numbers of 742, 1144, 1554 and 1962 | resistance, flow and pressure measured at the University of Waterloo (2002), read off figures | written down |

The concrete behind the measured heat sinks has the size Tari and Mehrtash (2013)
model it with, which they chose to fit; it adds to the uncertainty.

One heat sink alone runs by `heat-sinks-<fins>`, one of its powers by
`heat-sinks-<fins>-<watts>`, one flow of the duct by `ducted-heat-sink-<Reynolds
number>`, so that they can run on several computers. `MITCAD_FLOW_CELL` gives
these cells of another size (mm). Each says first how many cells and how much
memory it takes. What they need grows with the cells' third power, and their time
with the fourth:

| Set-up | Cells | Million cells | Memory |
|---|---|---|---|
| Upright heat sinks | 4.24 mm | 5 | 1 GB |
| | 3 mm | 15 | 2.4 GB |
| | 2.12 mm | 43 | 7 GB |
| | 1.5 mm, two through a fin | 120 | 19 GB |
| Half of the duct | 0.75 mm, three across a gap | 30 | 5 GB |

These are counted from the room's proportions, not measured.

**None of these benchmarks has run yet; their deviations belong here.**

Left out, also said with every result (`cooling_results::LIMITS`): the time the
warming takes, air whose properties follow its temperature, joints that resist
heat, radiation between bodies and inside a case, eddies smaller than the cells,
a fan's swirl and hub.
