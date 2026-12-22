# SPDX-License-Identifier: MIT
# Delete Face of the corner patches at both ends of one rounding (mitcad#5802,
# GitHub #1823), with the real kernel: tests/delete_face_corner_patches.json
# rebuilds the reported cube (sides and end rounded with 2), previews and
# adds the delete of both patches, recomputes and saves the design;
# tests/delete_face_corner_patches_reopen.json opens it again and checks both
# corners' trims, the picks reversed and each end alone;
# delete-face-corner-patches-reported-test.cmake opens the reporter's own
# design (MITCAD_MITCAD_REPORTED/github-1823/, skipped without it) with
# tests/delete_face_corner_patches_reported.json.
set(mitcad_delete_face_corner_patches "${CMAKE_CURRENT_BINARY_DIR}/delete_face_corner_patches")
file(MAKE_DIRECTORY "${mitcad_delete_face_corner_patches}")
add_test(NAME cli.delete_face_corner_patches
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/delete_face_corner_patches.json"
          --save "${mitcad_delete_face_corner_patches}/delete_face_corner_patches.mitcad")
set_tests_properties(cli.delete_face_corner_patches PROPERTIES
  WORKING_DIRECTORY "${mitcad_delete_face_corner_patches}"
  FIXTURES_SETUP cli_delete_face_corner_patches TIMEOUT 300)
add_test(NAME cli.delete_face_corner_patches_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/delete_face_corner_patches_reopen.json"
          --open "${mitcad_delete_face_corner_patches}/delete_face_corner_patches.mitcad")
set_tests_properties(cli.delete_face_corner_patches_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_delete_face_corner_patches}"
  FIXTURES_REQUIRED cli_delete_face_corner_patches TIMEOUT 300)
add_test(NAME cli.delete_face_corner_patches_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/delete-face-corner-patches-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/delete-face-corner-patches-reported-test.cmake")
set_tests_properties(cli.delete_face_corner_patches_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "delete face corner patches reported: skipped" TIMEOUT 300)
if(WIN32)
  foreach(mitcad_corner_test delete_face_corner_patches delete_face_corner_patches_reopen
          delete_face_corner_patches_reported)
    set_property(TEST cli.${mitcad_corner_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
