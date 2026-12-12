# SPDX-License-Identifier: MIT
# Only the parts library's own folders of designs kept as command scripts
# go into it (mitcad#4435, parts-library-folders-test.py): a folder of
# tools/libraries with a designs.json that make-parts-library.py's
# PARTS_DESIGN_FOLDERS does not list (the Gridfinity designs, published by
# MitCad Cloud's Community library) is left out, refused with --designs,
# and a dry generation of 2.13.0 has no gridfinity/ folder, design or
# preview; needs only Python.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.parts-library-folders
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/parts-library-folders-test.py"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/parts-library-folders")
  set_tests_properties(cli.parts-library-folders PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
