# SPDX-License-Identifier: MIT
# Delete Face of the corner patches at both ends of one rounding
# (mitcad#5802, GitHub #1823), with the real kernel:
# tests/delete_face_corner_patches.json rebuilds the reported cube (sides
# and end rounded with 2), previews and adds the delete of both patches and
# recomputes the design.
set(mitcad_delete_face_corner_patches "${CMAKE_CURRENT_BINARY_DIR}/delete_face_corner_patches")
file(MAKE_DIRECTORY "${mitcad_delete_face_corner_patches}")
add_test(NAME cli.delete_face_corner_patches
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/delete_face_corner_patches.json"
          --save "${mitcad_delete_face_corner_patches}/delete_face_corner_patches.mitcad")
set_tests_properties(cli.delete_face_corner_patches PROPERTIES
  WORKING_DIRECTORY "${mitcad_delete_face_corner_patches}" TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.delete_face_corner_patches APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
