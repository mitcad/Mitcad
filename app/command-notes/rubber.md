# Rubber in the Materials window and the Results panel (mitcad#6862)

`print/RubberProperties.*` (the Rubber group), `print/RubberLaw.*` (its values,
words and chart, plain Qt Core), `simulate/NonlinearSteps.*` (the results'
lines, chart and first picture); the model's *Rubber in nonlinear studies* in
`core/model-api/src/reference/simulation.md`.

- **The Rubber group** stands under the other groups of the Materials
  window's General tab. **Law** is Not a rubber, Neo-Hookean, Mooney–Rivlin or
  Yeoh; **Given by** is Constants (C10, C01, C20, C30, those the law takes,
  and the Largest stretch they hold for), Tensile test curve (Measured
  points: the stretch and the nominal stress) or Shore A hardness, which
  leaves only the neo-Hookean law. **Bulk modulus** may stay empty. The
  stresses are in the design's unit. The window's Search finds the group
  whole.
- **Saved whole:** the model takes a rubber only with all its values, so the
  group keeps what is typed and says what is still missing; the material
  keeps what it had until then. Complete values are tried with `rubber_fit`
  first: those that give no usable law stay in the fields with the reason
  under them, the others go to the material by `edit_material`, one undo
  step. A value stays in the group while another law or source is chosen, as
  long as the same material is shown.
- **Under the fields:** the constants found, the largest distance from the
  points and each law's, the stretch the law holds to, Young's modulus at a
  small stretch, and for a curve the fitted law drawn over the measured
  points (rings; `NoteChart::series` with marks and no line). A Shore A
  hardness is marked as a rough estimate, with its source.
- **Results** of a nonlinear study with rubber open on the **Contact
  pressure** when its contacts were calculated, else on the **Stretch**
  (`simulate::firstRubberQuantity`), as the study's eye does; what the study
  showed last in the session goes first. Stretch is one of the Result choices
  of such a study. The panel says the shown step's largest stretch and its
  body; the model's warning says when it passes the material's data.
- **Force over the movement:** for each Displacement support that moves its
  faces, of any nonlinear study, the movement and the force of every step as
  a table and as a chart, in mm and N or in and lbf. The units stand in the
  table's headings, and its movements and forces each line up on their
  decimals (`simulate::squeezeTable`, mitcad#6998); the only support is named
  over the table, several in their lines. Nothing once the study has changed
  after the solve.
- **Accessible names** of the group's controls are their visible labels
  (Law, Given by, Measured points); what a control is for is its tooltip.
- **Logged:** `Material rubber: <law>, <source>: <lines>` (`missing: <what>`,
  `refused: <why>`, `not a rubber`), `Material rubber chart: <chart>`,
  `Materials rubber <control> at x,y`, `Material <name> (<place>) rubber =
  <law>, <source>`, `Panel Results note stretch: …`, `Panel Results chart
  squeeze: …`, `Panel Results table squeeze: …`, `Panel Results decimal axis
  squeeze: Movement (mm) x <x>, <n> of <n> lines; Force (N) x <x>, …` (one x
  where the column's numbers share it).
- **Tests:** `tools/ui-simulate-rubber-test.sh` (Linux),
  `app.ui-windows-simulate-rubber`, `app.ui-macos-simulate-rubber`, in the
  Floating and the Docked layout on `tools/ui-scripts/simulate-rubber.json`;
  `rubberLawTests` in `app.unit`.
