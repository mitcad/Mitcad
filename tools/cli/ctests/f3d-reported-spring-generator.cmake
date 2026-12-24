# SPDX-License-Identifier: MIT
# A reported spring generator (mitcad#3769, mitcad#3819;
# f3d-reported-spring-generator-test.py): no item falls back and the stored
# bodies do not replace the replay (a rectangular pattern of an extrusion
# along an origin axis whose stored vector points against it, and a text
# extruded from a face up to another face), and its section, a spring's
# travel and four unused user parameters raised by 20 % in one opening
# rebuild without a failed feature (skipped without the design).
# cli.f3d_reported_spring_generator_sizes, twice a day
# (tools/test-categories.tsv, mitcad#6052: all the changes in one test took
# over 100 s): the saved design evaluated again, and its length, width (the
# text boxes stay square) and height, which make the plates' texts again.
# Both declare their peak memory (MITCAD_TEST_PEAK, tools/testrun/README.md):
# the import takes about 3.4 GiB, and under the 4 GiB limit of a test
# without a history it cut the last text extrusion short.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_spring_generator
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-spring-generator-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --part changes
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-spring-generator")
  add_test(NAME cli.f3d_reported_spring_generator_sizes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-spring-generator-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --part sizes
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-spring-generator-sizes")
  set_tests_properties(cli.f3d_reported_spring_generator cli.f3d_reported_spring_generator_sizes PROPERTIES
    TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_TEST_PEAK=3600M"
    SKIP_REGULAR_EXPRESSION "f3d reported spring generator: skipped")
endif()
