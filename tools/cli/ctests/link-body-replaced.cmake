# SPDX-License-Identifier: MIT
# Update Link follows a linked body whose id changed (mitcad#7366, GitHub
# mitcad/Mitcad#2034, link-body-replaced-test.py): joints, dimensions and a
# projection on the holes of a linked sheet metal plate stay on them when the
# Extrude Cut that cut the plate in two is replaced by a Sheet Cut; a hole
# that is gone, a rim cut away and holes cut in two are marked, each with its
# reason, and never taken for a neighbour.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.link_body_replaced
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/link-body-replaced-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/link-body-replaced")
  set_tests_properties(cli.link_body_replaced PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
