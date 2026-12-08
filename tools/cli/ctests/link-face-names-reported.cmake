# SPDX-License-Identifier: MIT
# Update Link keeps drawing dimensions and joints on the faces of a linked
# part whose Sketch1 moved them (mitcad#3643, GitHub mitcad/Mitcad#1242,
# link-face-names-reported-test.py): a 15 x 5.5 in board with two 0.5 in
# holes made through mitcad-cli mcp, its Sketch1 driven by parameters, linked
# into an assembly with a drawing's five dimensions (length, the holes from
# the ends and the side, a diameter) and two rigid joints on a hole and a
# side; the board made wider and its holes moved: after Update Link, after
# the opening's update_links and for a link saved before its faces' names
# were recorded, the dimensions are not broken and show the new values,
# the joints hold on the faces at their new places. A board without its
# second hole: an Update
# Link asked to hold lists that hole's dimension alone and changes nothing,
# made it marks that dimension broken and keeps the others.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.link_face_names_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/link-face-names-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/link-face-names-reported")
  set_tests_properties(cli.link_face_names_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
