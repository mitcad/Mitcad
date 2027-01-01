# SPDX-License-Identifier: MIT
# Tube ends coped to another tube with the real kernel (mitcad#7286;
# build-cope-test.py): round on round square, at 45 degrees and beside the
# axis, round on square, square on round, two braces at one point and a beam
# on a beam, the gap the same all round, the volumes and the templates by the closed form,
# also after the diameters change. All geometry synthetic.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.build_cope
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-cope-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-cope")
  set_tests_properties(cli.build_cope PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
