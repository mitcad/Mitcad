# SPDX-License-Identifier: MIT
# The size of a library's history (mitcad#4270, library-size-test.py):
# tools/libraries' library_size.py reads the limit from MAX_LIBRARY_SIZE,
# measures a throwaway clone's packed history with and without the
# folder's new files (the clone left as it was), and its report warns with
# little room and stops make-parts-library.py before a commit over the
# limit; library_keep.py keeps a preview whose new render differs only by
# noise and writes one with a changed square, a changed shade or another
# size; and it keeps a design (a block read back from STEP) whose body
# data differs only in the last bit of a number, and writes a renamed one
# and one with another block's body. Needs git and mitcad-cli.
find_package(Python3 COMPONENTS Interpreter QUIET)
find_package(Git QUIET)
if(Python3_Interpreter_FOUND AND GIT_EXECUTABLE)
  add_test(NAME cli.library-size
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-size-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/library-size")
  set_tests_properties(cli.library-size PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.library-size APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
