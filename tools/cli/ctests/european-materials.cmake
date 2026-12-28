# SPDX-License-Identifier: MIT
# A body of a European grade on the real kernel (mitcad#7235,
# tests/european_materials.json): S355J2 found by its number and made in the
# design, the body's mass by its density and a static study by its modulus and
# its yield strength; saved, and as it was when the design is opened again.
set(european_materials_design "${CMAKE_CURRENT_BINARY_DIR}/european-materials.mitcad")
add_test(NAME cli.european_materials
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/european_materials.json"
          --save "${european_materials_design}")
set_tests_properties(cli.european_materials PROPERTIES FIXTURES_SETUP cli_european_materials)
add_test(NAME cli.european_materials_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/european_materials_reopened.json"
          --open "${european_materials_design}")
set_tests_properties(cli.european_materials_reopened PROPERTIES FIXTURES_REQUIRED cli_european_materials)
