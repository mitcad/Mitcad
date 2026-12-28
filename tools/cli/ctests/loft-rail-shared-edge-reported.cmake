# SPDX-License-Identifier: MIT
# A Loft along one rail between two profiles that share an edge, on the
# reported wingtip of MitCad Cloud report #2553 (mitcad#7125, after
# mitcad#7061), in cloud-2553/ under MITCAD_MITCAD_REPORTED
# (loft-rail-shared-edge-reported-test.py): the design recomputes, the loft is
# one valid solid in which Check Geometry finds nothing, its profiles meet
# along the shared edge and its sides along the rail, and its volume and
# sections are those of the loft that stays at that edge (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.loft_rail_shared_edge_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/loft-rail-shared-edge-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/loft-rail-shared-edge-reported")
  set_tests_properties(cli.loft_rail_shared_edge_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "loft rail shared edge reported: skipped")
endif()
