# SPDX-License-Identifier: MIT
# Joints on the faces of library parts through another version and another
# size (mitcad#7934, library-part-faces-test.py): a library made in the test
# with a stand in three versions, linked in its row and with options; its
# faces in another order, one gone, a higher size and a row without it. Needs
# git.
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.library_part_faces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-part-faces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --work "${CMAKE_CURRENT_BINARY_DIR}/library-part-faces")
  set_tests_properties(cli.library_part_faces PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
