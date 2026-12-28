# SPDX-License-Identifier: MIT
# The holes CAM finds that Thread features threaded, on the geometry kernel
# (mitcad#7247; cam-thread-feature-holes-test.py): a modelled M6x1 and a
# cosmetic tapering NPT one on plain holes, their patterns, smaller copies with
# their own size's thread, a moved body and a derived one.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_thread_feature_holes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-thread-feature-holes-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-thread-feature-holes")
  set_tests_properties(cli.cam_thread_feature_holes PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
