# SPDX-License-Identifier: MIT
# A 6 mm fillet on two edges that mirror each other on a symmetric body
# (mitcad#6944), the reporter's design of MitCad Cloud report #2496, found
# by its content id in cloud-2496/ under MITCAD_MITCAD_REPORTED
# (fillet-mirror-edges-reported-test.py): the picks and their tangent chains
# mirror each other, so do the faces the fillet makes on each side, and each
# side's rounding ends where the wall it runs along ends (skipped without the
# design; the reduced body is geometry.fillet_mirror_edges). One run of
# mitcad-cli. The fillets are traced with the kernel's contours, which
# changes no result: a failure, an early one too, prints the trace.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_mirror_edges_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-mirror-edges-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-mirror-edges-reported")
  set_tests_properties(cli.fillet_mirror_edges_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_DRESSUP_TRACE=contours"
    SKIP_REGULAR_EXPRESSION "fillet mirror edges reported: skipped")
endif()
