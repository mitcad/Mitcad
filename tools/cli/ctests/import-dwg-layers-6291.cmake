# SPDX-License-Identifier: MIT
# The .dwg import hides the bodies on layers that are off (mitcad#6291): the
# reader's test drawing with a cube on a layer of an indexed color, one of a
# true color and one that is off, as an R2018 drawing stores them. All three
# come in, only the last one (Solid 4: Solid 1 is the drawing's scaled
# insert's) hidden. How each version stores a layer's color and off state is
# core.dwg's.
file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/dwg-layers-6291")
set(dwg_layers_6291 "${CMAKE_CURRENT_BINARY_DIR}/dwg-layers-6291/layers.dwg")
add_test(NAME cli.dwg_file_layers_6291
  COMMAND mitcad-cli import-dwg --write-test "${dwg_layers_6291}" --version R2018 --case layers)
set_tests_properties(cli.dwg_file_layers_6291 PROPERTIES FIXTURES_SETUP cli_dwg_layers_6291)
add_test(NAME cli.import_dwg_layers_6291 COMMAND mitcad-cli import-dwg "${dwg_layers_6291}")
set_tests_properties(cli.import_dwg_layers_6291 PROPERTIES FIXTURES_REQUIRED cli_dwg_layers_6291
  PASS_REGULAR_EXPRESSION
  "9 bodies \\(6 solids, 3 meshes. 9 valid\\), 2 components.*Hidden, as in the drawing: 1 bodies, 0 occurrences.*Checks: 5 of 5 pass.*/Solid 4 \\([^)]*\\) \\(hidden\\): volume 1\\.000 mm3")
