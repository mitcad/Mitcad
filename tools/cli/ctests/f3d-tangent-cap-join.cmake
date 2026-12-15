# SPDX-License-Identifier: MIT
# A hook design whose sweep starts from a plane tangent to a rod the replay
# leaves 5.9 µm through it (mitcad#4392; f3d-tangent-cap-join-test.cmake),
# the design found by its content id in MITCAD_F3D_BACKUP or
# MITCAD_F3D_CORPUS: Sweep1 verified, the body with the file's faces;
# skipped without the design.
add_test(NAME cli.f3d_tangent_cap_join
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-tangent-cap-join-test.cmake")
set_tests_properties(cli.f3d_tangent_cap_join PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "f3d tangent cap join: skipped")
