# SPDX-License-Identifier: MIT
# A reported spring generator (mitcad#3769, mitcad#3819;
# f3d-reported-spring-generator-test.py): no item falls back and the stored
# bodies do not replace the replay (a rectangular pattern of an extrusion
# along an origin axis whose stored vector points against it, and a text
# extruded from a face up to another face), and its length, width (the
# text boxes stay square), height, section, a spring's travel and four
# unused user parameters raised by 20 % rebuild without a failed feature
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_spring_generator
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-spring-generator-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-spring-generator")
  set_tests_properties(cli.f3d_reported_spring_generator PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported spring generator: skipped")
endif()
