# SPDX-License-Identifier: MIT
# Move Parting Line (mitcad#5972, MitCad Cloud report #2298) with the real
# kernel: tests/draft_move_parting_line.json drafts an 88 x 88 x 12 mm
# block's sides 3 degrees about XZ, Symmetric without the option (as before)
# and with it, Two Sides (a step face in the plane) and One Side, and
# refuses it with fixed edges. The geometry is
# geometry.draft_move_parting_line.
set(mitcad_draft_move_parting_line "${CMAKE_CURRENT_BINARY_DIR}/draft_move_parting_line")
file(MAKE_DIRECTORY "${mitcad_draft_move_parting_line}")
add_test(NAME cli.draft_move_parting_line
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/draft_move_parting_line.json"
          --save "${mitcad_draft_move_parting_line}/draft_move_parting_line.mitcad")
set_tests_properties(cli.draft_move_parting_line PROPERTIES
  WORKING_DIRECTORY "${mitcad_draft_move_parting_line}" TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.draft_move_parting_line APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
