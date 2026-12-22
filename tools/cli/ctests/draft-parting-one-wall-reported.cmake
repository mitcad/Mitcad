# SPDX-License-Identifier: MIT
# A Parting Line draft of one curved wall whose neighbour across the
# parting line falls away from it on the same side (mitcad#5808) on the
# reporter's design of MitCad Cloud report #2253, found by its content id in
# cloud-2253/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (draft-parting-one-wall-reported-test.py): without faces the draft is
# refused in words pointing to Faces (default side, Other Side, Flip Pull
# Direction); with the wall as its faces, 15 degrees with XY as the pull
# direction, the preview and the draft build one valid body, the rim and
# the cap stay, the wall makes 15 degrees with the XY plane at the rim; the
# flipped draft builds a valid body that shrinks (mitcad#5871); saved,
# reopened and edited it keeps the face and the direction (skipped without
# the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.draft_parting_one_wall_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/draft-parting-one-wall-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/draft-parting-one-wall-reported")
  set_tests_properties(cli.draft_parting_one_wall_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "draft parting one wall reported: skipped")
endif()
