<!-- SPDX-License-Identifier: MIT -->
# Simulate: the reading under the pointer, averaged and unaveraged (mitcad#8205)

Cloud report #2884. The model's side is in
`core/model-api/src/reference/simulation.md`, "Simulation: averaged, unaveraged
and one element's nodes".

## The reading

- While a structural study's results are in the view, the pointer over them reads
  the nearest node of the frontmost element it hits: a dot at the node on the
  drawn, displaced shape, and a card with the von Mises stress, the equivalent
  strain and the displacement, and before them the shown result when it is
  another one. The units are the legend's; the values do not depend on
  Deformation.
- It needs no click and no open panel. It selects nothing, adds no probe and
  changes no design. A click with Probes on still adds one probe where it clicks.
- It goes when the pointer misses the shape, is over the legend or leaves the
  view, when the camera moves, and when the view gets other results: another
  result, load case, side or study, or none. The next move reads again.
- The front element is found on the drawn triangles (`simulate::frontHit`), not by
  the view's picking: the bodies that are picked stand where they are undeformed.
  The view's section planes and Results' own Section count: what they take away is
  not hit.
- The numbers come from the query `simulation_element`, asked once for each element
  the pointer comes to. While a job has the design the pointer does not wait: there
  is no reading until a later move.
- Nothing is read on a shape that Animate moves, on a drop study's bodies after
  something broke, on temperatures, fatigue, vibration and flow pictures, on a
  member's diagram or on Show Mesh's mesh. Beams and shells have no strain in
  their card.

## Averaging

| Input | Id | Values |
|---|---|---|
| **Averaging**, under Result | `averaging` | Averaged (default), Unaveraged |

- It is shown for a stress or a strain of a study whose elements keep their own.
  A displacement has one value at a node, and the row is away.
- Unaveraged colors each element by its own values. The legend (its title ends
  with *(unaveraged)*), its limits, Min and Max, the probes' labels, Section,
  Iso-Surfaces, Path and the reading are of the same side.
- Changing it solves nothing and keeps the load case, the camera, Deformation and a
  Fixed range. It is kept for each study with the panel's other choices.
- The safety factor, the contact results and the panel's summary (largest stress,
  strength) are the averaged ones either way.

## Log lines

`Simulation reading: Static1 von_mises at 20.000,10.000,10.000: Von Mises stress:
12.3 MPa, Equivalent strain: 5.1e-05, Displacement: 0.0021 mm` (`von_mises
unaveraged` on that side), `Simulation reading: none` when it goes, `Simulation
reading refused: …` when the model does not answer; `Simulation view options:
Static1 unaveraged`.

Code: `simulate/ResultsReading.*`, `view/SimulationReadingOverlay.cpp`,
`simulate/MainWindowSimulateReading.cpp`. Tests: `app/tests/results_reading.cpp`
(the front element, its nodes, the values and their units), `ui-simulate` (the
reading over a solved block on both sides, gone when the pointer leaves, and no
probe from it).
