# SPDX-License-Identifier: MIT
# The cli tests' time scale helper in Python, test_time_scale.py
# (test-time-scale-test.py, mitcad#2683): with MITCAD_TEST_TIME_SCALE unset
# the factor 1, set to 3 the factor 3, a malformed value refused with the
# reason, and the failure message naming which limit applied.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.test_time_scale
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/test-time-scale-test.py" 1)
  set_tests_properties(cli.test_time_scale PROPERTIES TIMEOUT 60
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    ENVIRONMENT_MODIFICATION "MITCAD_TEST_TIME_SCALE=unset:")
  add_test(NAME cli.test_time_scale_set
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/test-time-scale-test.py" 3)
  set_tests_properties(cli.test_time_scale_set PROPERTIES TIMEOUT 60
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_TEST_TIME_SCALE=3")
endif()
# The same for the CMake scripts' helper, test-time-scale.cmake
# (test-time-scale-cmake-test.cmake): unset, empty, 3, 100 and refused
# values, each in an environment of its own.
add_test(NAME cli.test_time_scale_cmake
  COMMAND "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/test-time-scale-cmake-test.cmake")
set_tests_properties(cli.test_time_scale_cmake PROPERTIES TIMEOUT 60)
