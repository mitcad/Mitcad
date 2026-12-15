# SPDX-License-Identifier: MIT
# Delete Face of a wall of a closed channel beside a pipe's cut, the channel
# filled (mitcad#4226; f3d-channel-wall-delete-test.cmake): two versions of
# a design found by their content ids in MITCAD_F3D_BACKUP or
# MITCAD_F3D_CORPUS, DeleteFace1 and DeleteFace2 verified; each skipped
# without its design. One test per design (mitcad#4897): the two imports one
# after the other took 150 to 270 s in one test, and 340 to 410 s on a
# loaded check machine; each is about half of it.
foreach(channel_wall_design IN ITEMS ebd77010 a33cb893)
  add_test(NAME cli.f3d_channel_wall_delete.${channel_wall_design}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${channel_wall_design}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-channel-wall-delete-test.cmake")
  set_tests_properties(cli.f3d_channel_wall_delete.${channel_wall_design} PROPERTIES TIMEOUT 600
    SKIP_REGULAR_EXPRESSION "f3d channel wall delete: skipped")
endforeach()
