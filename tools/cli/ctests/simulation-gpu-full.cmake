# SPDX-License-Identifier: MIT
# The reported block of GitHub mitcad/Mitcad#2020 (mitcad#7295) on a GPU whose
# memory is full (simulation-gpu-full-test.py): each fault is planned, the CPU
# solves the study and the answer says why, or the refusal is in words; no run
# ends the program. here-only: the cluster nodes have no Vulkan driver, so it
# would be skipped there (as core.fea_gpu). Skipped without an adapter.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_gpu_full
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-gpu-full-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-gpu-full")
  set_tests_properties(cli.simulation_gpu_full PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "simulation gpu full: skipped"
    LABELS here-only)
endif()
