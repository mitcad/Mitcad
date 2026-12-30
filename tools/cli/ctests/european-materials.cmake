# SPDX-License-Identifier: MIT
# A body of a European grade on the real kernel (mitcad#7235,
# tests/european_materials.json): S355J2 found by its number and made in the
# design, the body's mass by its density and a static study by its modulus and
# its yield strength.
add_test(NAME cli.european_materials
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/european_materials.json")
