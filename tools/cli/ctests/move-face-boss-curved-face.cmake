# SPDX-License-Identifier: MIT
# Move Face of a boss standing on a concave curved face, moved whole over the
# flat beside it (mitcad#5887, GitHub #1833), with the real kernel:
# tests/move_face_boss_curved_face.json builds the case like the report and
# moves the boss onto the flat (its wall continued down to it), along the
# curve and towards the wall (as before) and off the body (refused);
# move-face-boss-curved-face-reported-test.cmake opens the reporter's own
# design (MITCAD_MITCAD_REPORTED/github-1833/, skipped without it) with
# tests/move_face_boss_curved_face_reported.json.
add_test(NAME cli.move_face_boss_curved_face
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/move_face_boss_curved_face.json")
set_tests_properties(cli.move_face_boss_curved_face PROPERTIES TIMEOUT 300)
add_test(NAME cli.move_face_boss_curved_face_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/move-face-boss-curved-face-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/move-face-boss-curved-face-reported-test.cmake")
set_tests_properties(cli.move_face_boss_curved_face_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "move face boss curved face reported: skipped" TIMEOUT 300)
if(WIN32)
  foreach(mitcad_boss_test move_face_boss_curved_face move_face_boss_curved_face_reported)
    set_property(TEST cli.${mitcad_boss_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
