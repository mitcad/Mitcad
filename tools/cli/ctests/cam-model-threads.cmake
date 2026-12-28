# SPDX-License-Identifier: MIT
# CAM takes the threads of a setup's bodies as the design has them, on the
# real kernel (mitcad#7221; cam-model-threads-test.py): Make Hole Operations,
# Generate and Post Process on a design's own hole, a linked plate's and a
# part's made with options, each drilled and tapped with its own thread;
# Thread features on a boss and in a bore, modelled and cosmetic, and on a
# copy at half the size; a shaft's modelled thread for a lathe's Threading.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_model_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-model-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-model-threads")
  set_tests_properties(cli.cam_model_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
