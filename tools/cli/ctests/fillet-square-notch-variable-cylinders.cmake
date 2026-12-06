# SPDX-License-Identifier: MIT
# Square notches centred on a cylinder's top rim, the top's outer loop rounded
# with a variable radius whose side walls' roundings run past the rim
# (mitcad#3500, the stress corpus' cylinder items of the "fillet wider than
# the face" group; port patches 3383 and 3500): each one valid body, with the
# volume the geometry kernel alone takes.
add_test(NAME cli.fillet_square_notch_variable_cylinders
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_square_notch_variable_cylinders.json")
set_tests_properties(cli.fillet_square_notch_variable_cylinders PROPERTIES TIMEOUT 300)
