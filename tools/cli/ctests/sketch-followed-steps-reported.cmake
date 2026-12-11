# SPDX-License-Identifier: MIT
# A design saved by 0.84 rebuilds as it did there: the reporter's design of
# GitHub mitcad/Mitcad#1475 (mitcad#4248), found by its content id in
# github-1475/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (sketch-followed-steps-reported-test.py): a sketch on a face that follows
# a 5 mm move with a 0.2 mm aligned distance in it is solved in the steps of
# its size, as in 0.84, so every one of the 425 features builds with no
# error and no warning and the swept body has 0.84's faces (skipped without
# the design; the steps are unit-tested in core/sketch's
# followed_steps_4248_tests).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_followed_steps_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-followed-steps-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-followed-steps-reported")
  set_tests_properties(cli.sketch_followed_steps_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sketch followed steps reported: skipped")
  if(WIN32)
    set_property(TEST cli.sketch_followed_steps_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
