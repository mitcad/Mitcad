# SPDX-License-Identifier: MIT
# Measure on open edges of surface bodies (mitcad#6374, GitHub
# mitcad/Mitcad#1902) on the real kernel: a straight one of an open box and
# a round one of a tube measured alone (length, circle, axis), against a
# face, a named edge and each other; an opening that is not there refused.
add_test(NAME cli.measure_open_edges_6374
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_open_edges_6374.json")
set_tests_properties(cli.measure_open_edges_6374 PROPERTIES TIMEOUT 100)
