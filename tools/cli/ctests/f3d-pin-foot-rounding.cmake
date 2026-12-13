# SPDX-License-Identifier: MIT
# Pins' foot roundings whose contact circles touch the plate's outer edges
# (mitcad#4173; f3d-pin-foot-rounding-test.cmake), the reported design
# found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS:
# Fillet10 verified, adding one torus and a corner piece per pin, the base
# at the file's volume and faces (mitcad#4363), C-Pattern3
# repeating Fillet4 on its copies (mitcad#4274), the suppressed Fillet11
# with its definition (mitcad#4363); skipped without the design.
add_test(NAME cli.f3d_pin_foot_rounding
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-pin-foot-rounding-test.cmake")
set_tests_properties(cli.f3d_pin_foot_rounding PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d pin foot rounding: skipped")
