# SPDX-License-Identifier: MIT
# 600 holes cut into a plate one by one, each a Hole feature evaluated on its
# own, end within 30 s (mitcad#8037, many-cuts-one-by-one-test.py): each took
# longer than the one before it. The limit is the script's; TIMEOUT is only for
# a run that hangs. Alone on a
# cluster node, as it is timed (W-789).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.many_cuts_one_by_one
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/many-cuts-one-by-one-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/many-cuts-one-by-one")
  set_tests_properties(cli.many_cuts_one_by_one PROPERTIES TIMEOUT 60 RUN_SERIAL TRUE
    LABELS "timing;node-only" ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.many_cuts_one_by_one APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
