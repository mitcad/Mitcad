# SPDX-License-Identifier: MIT
# The mount frame that fits the place picked (mitcad#7310,
# mount-frame-choice-test.py): a fitting's threaded end goes into the thread
# of a collar whose outer edge is picked, its press end onto a pipe.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.mount_frame_choice
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mount-frame-choice-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --scripts "${CMAKE_SOURCE_DIR}/tools/ui-scripts"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mount-frame-choice")
  set_tests_properties(cli.mount_frame_choice PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
