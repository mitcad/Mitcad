# SPDX-License-Identifier: MIT
# Mount Component on a flat face of any solid body with the real kernel
# (mitcad#6892; build-mount-face-test.py): a bracket on an imported STEP
# block, drilled and then tapped; on a plate linked from another file, whose
# holes are the assembly's, the linked file unchanged and the holes cut again
# after Update Link; on one of four occurrences of a plate; and on a plate
# with a matching pattern of threaded holes, four screws and nothing cut.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.build_mount_face
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-mount-face-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-mount-face")
  set_tests_properties(cli.build_mount_face PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
