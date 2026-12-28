# SPDX-License-Identifier: MIT
# Airfoils from files with the kernel (mitcad#6186).
# tests/airfoil_file.json: a sketch airfoil from a file's text extruded, its
# chord driving the solid and a dimension of another sketch, turned,
# replaced by a second file and kept when one is refused; a wing with a file
# at its root and a generated tip, and the refusal of a sharp end against a
# finite one.
set(airfoil_file_design "${CMAKE_CURRENT_BINARY_DIR}/airfoil-file.mitcad")
add_test(NAME cli.airfoil_file
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/airfoil_file.json" --save "${airfoil_file_design}")
set_tests_properties(cli.airfoil_file PROPERTIES TIMEOUT 100)
