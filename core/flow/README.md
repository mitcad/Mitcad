# mitcad-flow

The airflow around still bodies (mitcad#6076): drag, lift, side force and the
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
  CPU's cores or by compute shaders. Both do the same steps.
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
  flow so far.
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
| Sliding lid, Re 100 (Ghia, Ghia, Shin 1982) | the middle line's speeds | 2 % of the lid's, 48 cells |
| Rod in a channel, Re 20 (Schaefer, Turek 1996) | drag 5.5795 | 2.5 %, 10 cells |
| Sphere, Re 100 (Johnson, Patel 1999) | drag 1.08, wake 0.88 diameters | 8 % and 20 %, 24 cells |
| Long bar across the wind, Re 100, the product's start and lengths (arXiv 1901.08766, table 2) | drag 1.33 to 1.34, lift ±0.28 to ±0.37, shedding 0.163 to 0.169 | drag 1.33 to 1.65 between walls 5 widths away, lift ±0.25 to ±0.42, shedding 10 %; 10 cells |

With `MITCAD_FLOW_BENCHMARKS` set to `all` or to a name, at the sizes a study
uses; each prints its row:

| Name | Case | Published | Held to |
|---|---|---|---|
| `cavity` | Sliding lid, Re 100, 400, 1000, 128 cells | Ghia, Ghia, Shin 1982 | 1 % of the lid's speed |
| `cylinder` | Rod in a channel, Re 20 and 100, 40 cells | drag 5.5795; highest drag 3.22 to 3.24, shedding 0.30 | 1 %; 3 %, 2 % |
| `sphere` | Sphere, Re 100, 250, 300, 64 cells | drag 1.08, 0.70, 0.656; shedding 0.134 to 0.139 | 5 % |
| `sphere-fast` | Sphere, Re 1000, 3000, 10,000, 100 cells | drag at 1000 0.451 to 0.534; the others Morrison's fit | at 1000 in the range; the others written down |
| `plates` | Low plates, aspect 1, 2, 4, Re 300 | Taira, Colonius 2009, figure 7 | written down; lift under Helmbold's |
| `car` | Car body with a 25° back | drag 0.285 (Ahmed, Ramm, Faltin 1984) | not expected; written down |

**The deviations found belong here once the benchmarks have run; none has run
yet.**

## The GPU

The ctest `core.flow_gpu` steps a sphere over the ground on both backends and
holds the GPU's drag within 0.5 % of the CPU's. It runs where a Vulkan driver is
there, an emulation too, and says when it is skipped (`core/fea/gpu-check.cmake`).

## Limits

The air has one density (refused above 0.3 times the speed of sound). The bodies
stand still and stiff in a steady wind, their surfaces are smooth, the oncoming
air has no turbulence. Walls and gaps under two or three cells are not seen as
they are. A wing's lift and stall at flying speeds belong to an aircraft study.
