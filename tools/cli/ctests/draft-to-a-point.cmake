# SPDX-License-Identifier: MIT
# A block's sides drafted to a point by a formula's angle (mitcad#8035) with
# the real kernel: tests/draft_to_a_point.json makes the pyramid, rounds a
# bottom edge, changes the angle to a smaller one, one too steep (refused)
# and back. The geometry is geometry.draft_to_a_point.
set(mitcad_draft_to_a_point "${CMAKE_CURRENT_BINARY_DIR}/draft_to_a_point")
file(MAKE_DIRECTORY "${mitcad_draft_to_a_point}")
add_test(NAME cli.draft_to_a_point
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/draft_to_a_point.json"
          --save "${mitcad_draft_to_a_point}/draft_to_a_point.mitcad")
set_tests_properties(cli.draft_to_a_point PROPERTIES
  WORKING_DIRECTORY "${mitcad_draft_to_a_point}" TIMEOUT 100)
if(WIN32)
  set_property(TEST cli.draft_to_a_point APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
