# SPDX-License-Identifier: MIT
# The holes CAM finds where threads took their drilled walls, on the geometry
# kernel (mitcad#7246; cam-threaded-bores-test.py): modelled and cosmetic
# 1/2-14 NPT holes in a plate thicker and one thinner than their taper, their
# copies by a pattern and a mirror, and M6 holes under later cuts.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_threaded_bores
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-threaded-bores-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-threaded-bores")
  set_tests_properties(cli.cam_threaded_bores PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
