# SPDX-License-Identifier: MIT
# The pneumatic cylinder designs (mitcad#4955), command scripts in
# tools/libraries/pneumatic-cylinders: built into a library by
# script_designs.py with every row, checked; each cylinder inserted with its
# options, its rod driven to the stroke and refused past it, the stroke
# changed and the limit with it; a cylinder placed on a plate by its rear
# frame, a rod clevis joined to its rod end's frame (on the Rod) following
# the rod when it is driven and in a motion study, a flange on its front
# frame, a foot and a flange of three bores put on a profile by build_mount
# without a mount setup step (mitcad#6095); a physical material on every
# body, the masses of an inserted cylinder and Update Link from the designs
# without materials (mitcad#6271, pneumatic-cylinders-materials-test.py)
# (pneumatic-cylinders-library-test.cmake, tests/pneumatic-cylinders).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pneumatic_cylinders_library
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DPYTHON=${Python3_EXECUTABLE}"
            "-DLIBRARIES=${PROJECT_SOURCE_DIR}/tools/libraries"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests/pneumatic-cylinders"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/pneumatic-cylinders-library"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/pneumatic-cylinders-library-test.cmake")
  set_tests_properties(cli.pneumatic_cylinders_library PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
