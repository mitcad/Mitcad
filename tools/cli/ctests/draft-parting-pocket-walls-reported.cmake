# SPDX-License-Identifier: MIT
# A Parting Line draft of a pocket's three walls at once, which meet at
# sharp corners (mitcad#6032), on the reporter's design of MitCad Cloud
# report #2337, found by its content id in cloud-2337/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (draft-parting-pocket-walls-reported-test.py): without faces the draft is
# refused in words pointing to Faces (default side, Other Side, Flip Pull
# Direction, both); with the three walls as its faces, 7 degrees with Z as
# the pull direction, the preview and the draft build one valid body, the
# rim and the top stay, each wall makes 7 degrees with the XY plane at the
# rim's corners, Tangent Chain on builds the same body; the flipped draft
# builds a valid body that shrinks; saved, reopened and edited it keeps the
# faces; Draft2 and Draft3 rebuild as saved (skipped without the design). Two
# runs of mitcad-cli, a session on the design and one on the design saved, each
# case added, asked about and undone (mitcad#6758: a run for each took 160 s).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.draft_parting_pocket_walls_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/draft-parting-pocket-walls-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/draft-parting-pocket-walls-reported")
  set_tests_properties(cli.draft_parting_pocket_walls_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "draft parting pocket walls reported: skipped")
endif()
