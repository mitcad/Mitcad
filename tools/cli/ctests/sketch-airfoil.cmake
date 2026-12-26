# SPDX-License-Identifier: MIT
# Airfoils of sketches with the kernel (mitcad#6184): a NACA 2412 and a 0012
# close one region each, the first is extruded, a loft runs between them,
# and a changed chord and thickness move both solids and a dimension of
# another sketch while the faces keep their names.
add_test(NAME cli.sketch_airfoil
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_airfoil.json")
