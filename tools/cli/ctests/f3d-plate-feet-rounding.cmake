# SPDX-License-Identifier: MIT
# A plate's underside rounded along the conical feet of bosses and a
# bracket's side rounded along a bevel (mitcad#4481;
# f3d-plate-feet-rounding-test.cmake), the design and its earlier copy found
# by their content ids in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Fillet3
# and Fillet1 parametric and verified without a retry, nothing else falling
# back but OffsetFaces1; skipped without the designs.
add_test(NAME cli.f3d_plate_feet_rounding
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-plate-feet-rounding-test.cmake")
set_tests_properties(cli.f3d_plate_feet_rounding PROPERTIES TIMEOUT 2400
  SKIP_REGULAR_EXPRESSION "f3d plate feet rounding: skipped")
