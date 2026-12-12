# SPDX-License-Identifier: MIT
# Split Body and Split Face with open sketch curves as the tool (GitHub
# mitcad/Mitcad#1450, mitcad#4236), on plates rebuilt from the report, with
# the real kernel: a line across a plate splits it into two halves, an open
# chain of two lines cuts a corner off (also with no curves listed), the
# line splits the plate's top face in two, and a closed rectangle still
# splits by its region with its cut faces named after its segments. Open
# curves that cross (GitHub mitcad/Mitcad#1554, mitcad#4456) each cut: two
# crossing lines make four quarters (the whole sketch or the lines chosen),
# two crossing jigsaw chains of lines and arcs four pieces, and the crossing
# lines split the top face in four; two parallel lines still make three.
add_test(NAME cli.split_open_curves_reported
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/split_open_curves_reported.json")
