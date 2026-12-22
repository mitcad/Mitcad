# SPDX-License-Identifier: MIT
# Move Face of a round boss moved half over its plate's edge and lifted, so
# that its foot floats free (mitcad#5934): tests/move_face_boss_over_edge.json
# builds the plate and boss, moves the boss (its wall continued down to the
# plate's top all round, the half past the side ended on the top's plane)
# and moves it wholly past the side (refused).
add_test(NAME cli.move_face_boss_over_edge
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/move_face_boss_over_edge.json")
set_tests_properties(cli.move_face_boss_over_edge PROPERTIES TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.move_face_boss_over_edge APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
