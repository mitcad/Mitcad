# SPDX-License-Identifier: MIT
# The three springs of GitHub #2168 (mitcad#8169), in github-2168/ under
# MITCAD_MITCAD_REPORTED (closed-spring-reported-test.py), a test for each, as
# they take long and have nothing to do with each other: a coil with wire as
# thick as its pitch and its loops joined; .bodies, five sweeps joined into one
# body; .composite, a sweep along a composite curve's own picks. Each with a
# view of it (skipped without the designs).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.closed_spring_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/closed-spring-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --design coil
            --work "${CMAKE_CURRENT_BINARY_DIR}/closed-spring-reported")
  add_test(NAME cli.closed_spring_reported.bodies
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/closed-spring-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --design bodies
            --work "${CMAKE_CURRENT_BINARY_DIR}/closed-spring-reported")
  add_test(NAME cli.closed_spring_reported.composite
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/closed-spring-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --design composite
            --work "${CMAKE_CURRENT_BINARY_DIR}/closed-spring-reported")
  set_tests_properties(cli.closed_spring_reported cli.closed_spring_reported.bodies
    cli.closed_spring_reported.composite PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "closed spring reported: skipped")
endif()
