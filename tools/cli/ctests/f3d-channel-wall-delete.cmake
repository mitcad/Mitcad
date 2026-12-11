# SPDX-License-Identifier: MIT
# Delete Face of a wall of a closed channel beside a pipe's cut, the channel
# filled (mitcad#4226; f3d-channel-wall-delete-test.cmake): two versions of
# a design found by their content ids in MITCAD_F3D_BACKUP or
# MITCAD_F3D_CORPUS, DeleteFace1 and DeleteFace2 verified; skipped without
# the designs.
add_test(NAME cli.f3d_channel_wall_delete
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-channel-wall-delete-test.cmake")
set_tests_properties(cli.f3d_channel_wall_delete PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "f3d channel wall delete: skipped")
