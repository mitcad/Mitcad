# SPDX-License-Identifier: MIT
# Joints on the walls of a sheet metal library part (mitcad#7978,
# library-wall-faces-test.py): a library made in the test with a plate in four
# versions, one of which does not build; linked in its row and taken to a wider
# size, and with options over the version that does not build. Needs git.
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.library_wall_faces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-wall-faces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --work "${CMAKE_CURRENT_BINARY_DIR}/library-wall-faces")
  set_tests_properties(cli.library_wall_faces PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
