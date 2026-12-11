# SPDX-License-Identifier: MIT
# A closed Shell 2 inside of a drum with five rings of 24 radial bores and
# seven small bosses on its top (mitcad#2968, the CAD acid tests' acid-8
# shell stage): one body, hollow at the centre, the walls of neighbouring
# bores merged where they come closer than twice the wall
# (tests/shell_closed_void_drum_bore_rings.json).
add_test(NAME cli.shell_closed_void_drum_bore_rings
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_closed_void_drum_bore_rings.json")
set_tests_properties(cli.shell_closed_void_drum_bore_rings PROPERTIES TIMEOUT 600)
