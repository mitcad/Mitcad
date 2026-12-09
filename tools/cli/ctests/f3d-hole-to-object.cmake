# SPDX-License-Identifier: MIT
# A hole up to a construction plane (mitcad#3960; f3d-hole-to-object-test.cmake),
# found by its content id in MITCAD_F3D_MODELS: fully parametric with its
# inputs read and the file's volume; skipped without the design.
add_test(NAME cli.f3d_hole_to_object
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-hole-to-object-test.cmake")
set_tests_properties(cli.f3d_hole_to_object PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "hole to object: skipped")
