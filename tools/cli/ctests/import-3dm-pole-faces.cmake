# SPDX-License-Identifier: MIT
# Faces of .3dm B-reps that run to a pole (mitcad#8190,
# import-3dm-pole-faces-test.py): the test writer's cones to their apex and its
# ball with a flat, and the model of GitHub #2210 against the STEP file of the
# same part (that part only where github-2210/ is under MITCAD_MITCAD_REPORTED).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.import_3dm_pole_faces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/import-3dm-pole-faces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/import-3dm-pole-faces")
  set_tests_properties(cli.import_3dm_pole_faces PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
