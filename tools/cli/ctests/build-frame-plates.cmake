# SPDX-License-Identifier: MIT
# A steel frame with the real kernel (mitcad#7286;
# build-frame-plates-test.py): four base plates, an end plate bolted to a
# post, a splice plate, two gussets and all welds, each body's volume by
# hand, the holes' places, no overlap but the bolts' threads; the same
# opened again, flattened and read back from STEP. Needs git (the bolts'
# library is made and fetched in the test's folder).
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.build_frame_plates
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-frame-plates-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --generator "${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-frame-plates")
  set_tests_properties(cli.build_frame_plates PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
