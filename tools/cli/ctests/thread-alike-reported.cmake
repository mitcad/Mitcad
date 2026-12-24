# SPDX-License-Identifier: MIT
# Modeled threads of many alike holes on the reported design of MitCad
# Cloud report #1304 (mitcad#3750, after mitcad#3682), found in cloud-1304/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (thread-alike-reported-test.py): Hole1's M12 thread in 16 of its 100
# countersunk holes builds with every wall's own tools
# (MITCAD_THREAD_SHARE=0) and shared; shared, the thread trace shows 15 walls
# taking moved copies of the first one's tools and of the faces its grooves'
# cut made (mitcad#6079), and both builds have the same faces, names and
# volume. cli.thread_alike_reported_hundred, twice a day
# (tools/test-categories.tsv, mitcad#6052: the hundred threads cut twice took
# over 100 s): the design as reported, shared, 99 walls copied (skipped
# without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.thread_alike_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/thread-alike-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --part compare
            --work "${CMAKE_CURRENT_BINARY_DIR}/thread-alike-reported")
  add_test(NAME cli.thread_alike_reported_hundred
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/thread-alike-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --part hundred
            --work "${CMAKE_CURRENT_BINARY_DIR}/thread-alike-reported-hundred")
  set_tests_properties(cli.thread_alike_reported cli.thread_alike_reported_hundred PROPERTIES TIMEOUT 1200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "thread alike reported: skipped")
endif()
