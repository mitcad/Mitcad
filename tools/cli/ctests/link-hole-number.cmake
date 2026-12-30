# SPDX-License-Identifier: MIT
# Update Link never moves a joint to the hole next to its own (mitcad#7443,
# GitHub mitcad/Mitcad#2034, link-hole-number-test.py): two holes that one
# Extrude Cut made in a linked sheet metal plate, their walls named by a
# number since a later Sheet Cut; with either of them deleted the joint on
# the other holds there and the joint on the deleted one is marked.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.link_hole_number
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/link-hole-number-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/link-hole-number")
  set_tests_properties(cli.link_hole_number PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
