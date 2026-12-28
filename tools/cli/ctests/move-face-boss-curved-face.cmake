# SPDX-License-Identifier: MIT
# Move Face of a boss standing on a concave curved face, moved whole over
# the flat beside it (mitcad#5887, GitHub #1833), with the real kernel:
# tests/move_face_boss_curved_face.json builds the case like the report and
# moves the boss onto the flat (its wall continued down to it), along the
# curve and towards the wall (as before) and off the body (refused).
add_test(NAME cli.move_face_boss_curved_face
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/move_face_boss_curved_face.json")
set_tests_properties(cli.move_face_boss_curved_face PROPERTIES TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.move_face_boss_curved_face APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
