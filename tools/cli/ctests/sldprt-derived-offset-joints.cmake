# SPDX-License-Identifier: MIT
# Derived offsets of sketches on the parts' faces
# (mitcad#5533): parts of the private .sldprt corpus under
# MITCAD_SLDPRT_CORPUS, by content id (sldprt-derived-offset-joints-test.py):
# one whose offset results meet where the file's curves cross, and one of each
# group whose relations named points the offset computes. No sketch's notes
# say its offset was left out (skipped without the parts).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(BUILD_TESTING AND Python3_Interpreter_FOUND)
  add_test(NAME sldprt.derived_offset_joints
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-derived-offset-joints-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sldprt-derived-offset-joints")
  set_tests_properties(sldprt.derived_offset_joints PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sldprt derived offset joints: skipped"
    PASS_REGULAR_EXPRESSION "sldprt derived offset joints: ok"
    LABELS corpus)
endif()
