# SPDX-License-Identifier: MIT
# The XT import (mitcad#5979) on its test files (mitcad-cli import-xt
# --write-test), in the text form (the neutral binary form, the refused
# machine-dependent one and foreign geometry: core.xt): a 10 mm cube, an
# exact valid solid of 1000 mm³ with its red face; and an assembly of two
# instances of one named cube: one component Block with two occurrences,
# 100 mm along x and, a quarter turn about z, 50 mm along y and 20 mm up.
set(dir_xt "${CMAKE_CURRENT_BINARY_DIR}/xt")
add_test(NAME cli.xt_files COMMAND mitcad-cli import-xt --write-test "${dir_xt}")
set_tests_properties(cli.xt_files PROPERTIES FIXTURES_SETUP cli_xt)
add_test(NAME cli.import_xt_text
  COMMAND mitcad-cli import-xt "${dir_xt}/Cube.x_t" --check)
set_tests_properties(cli.import_xt_text PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "Imported Cube\\.x_t \\(text form, modeler version 2501213\\): 1 bodies.*Cube: valid solid, 6 faces, volume 1000\\.000 mm³, 1 faces colored.*holds its own geometry: pass.*pass")
add_test(NAME cli.import_xt_assembly_x_t
  COMMAND mitcad-cli import-xt "${dir_xt}/Frame.x_t" --check)
set_tests_properties(cli.import_xt_assembly_x_t PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "an assembly of 1 parts, 0 sub-assemblies, 2 occurrences placed.*component Block: part, 2 occurrences.*occurrence of Block at \\(100\\.000, 0\\.000, 0\\.000\\) mm, x axis \\(1\\.000, 0\\.000, 0\\.000\\), z axis \\(0\\.000, 0\\.000, 1\\.000\\).*occurrence of Block at \\(0\\.000, 50\\.000, 20\\.000\\) mm, x axis \\(0\\.000, 1\\.000, 0\\.000\\), z axis \\(0\\.000, 0\\.000, 1\\.000\\).*Block: valid solid, 6 faces, volume 1000\\.000 mm³, 1 faces colored.*every instance placed: pass.*pass")
