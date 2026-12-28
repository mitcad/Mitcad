<!-- SPDX-License-Identifier: MIT -->
# The Simulate workspace's range, estimate, infill and topology texts (mitcad#6973)

Each of these texts is one whole sentence to translate, or one for each line
of a note. Its places take names, numbers and values with their units
("12 s", "0.31 mm"), never another translated text, and a count beside its
word takes Qt's plural forms (`%n`, or `%Ln` with its digits grouped). Where
`durationText` has words and no value ("less than a second"), the text has a
sentence of its own.

- **Parameter Range's progress**, in the status line and in the panel:
  `rangeSolvingText` in `simulate/FlowStudy.cpp`, "Solving Propeller1's
  range: step 2 of 5, about 12 s left"; the time is left out until it is
  known.
- **Its count of steps and time before the start**: `rangeEstimateText`, "5
  steps, about 12 s"; with parameters the study does not list yet
  `rangeAddsText`, "5 steps. Solve Range also adds Pitch to the study's
  design parameters."
- **Incoming Flow's estimate** under Detail: `airflowEstimateLines` in
  `simulate/AirflowResults.cpp`, "3,100,000 cells of 0.31 mm, 710 MB of
  memory" and "At most 5 min on CPU". `cellsShown` rounds the count: whole
  thousands from ten thousand on, tenths of a million from a million, whole
  millions from ten.
- **An optimized infill's note** in Results: `infillNote` in
  `simulate/InfillResults.cpp`, "Optimized infill: 3 wall loops", and a line
  for each count tried, "3 wall loops (chosen): infill 21.4 %, stiffness
  1.18, safety 2.10 material, 1.46 layers". A stiffness or a safety factor
  the results do not have is a dash, "–", in every language (mitcad#7143).
- **A topology study**: `simulate/OptimizedShapeText.cpp` has the legend's
  title, "Optimized shape, iteration 12", and Optimization History's lines,
  "12: compliance 1230 N·mm, volume 35.2 %" and, with a stress limit, "…,
  stress 118 MPa of 125 MPa". The log line's ", iteration 12" is not
  translated.

Tests: `flow_study`, `airflow_results`, `infill_results` and
`optimized_shape_text` in app.unit hold the texts and that each is one lookup
in the catalogs (`app/tests/AskedTexts.hpp` notes the lookups).
