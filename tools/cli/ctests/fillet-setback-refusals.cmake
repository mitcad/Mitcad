# SPDX-License-Identifier: MIT
# Setback Corners refused by the geometry with nothing changed (mitcad#4000,
# follow-up of mitcad#3952): a new fillet and an edit with a setback too
# small, longer than an edge, two that leave none of an edge, one where no
# corner is set back and one of another body; the panel's preview of a
# fillet on each of two bodies with the second body's corner listed at its
# worked-out 4.5 mm, which leaves that body as it was
# (tests/fillet_setback_refusals.json).
add_test(NAME cli.fillet_setback_refusals
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_setback_refusals.json")
set_tests_properties(cli.fillet_setback_refusals PROPERTIES TIMEOUT 300)
