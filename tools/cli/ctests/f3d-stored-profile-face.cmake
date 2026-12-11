# SPDX-License-Identifier: MIT
# An extrusion of a face no state of the file's history holds, by the
# stored copy the file keeps of it (mitcad#4225;
# f3d-stored-profile-face-test.cmake), on a design of MITCAD_F3D_BACKUP and
# its other version under MITCAD_F3D_CORPUS found by their content ids: the
# item parametric, verified and read, extruded from the stored face; skipped
# without the designs.
add_test(NAME cli.f3d_stored_profile_face
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-stored-profile-face"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-stored-profile-face-test.cmake")
set_tests_properties(cli.f3d_stored_profile_face PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "stored profile face: skipped")
