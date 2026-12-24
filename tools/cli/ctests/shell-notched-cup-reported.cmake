# SPDX-License-Identifier: MIT
# Shell of the reporter's notched cup of mitcad#5467 (GitHub #1750: the
# shell never ended), the design in github-1750/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-notched-cup-reported-test.py): 2 mm inside with the top, the
# notch's round (with and without Tangent Chain), the pocket's floor or the
# bottom removed, and closed, Sharp and Rounded, each previewed and committed
# within 30 s with a valid wall (the round with Tangent Chain, Rounded, may
# be refused in words; the Sharp walls that keep the notch's sides took 45 to
# 75 s a run before OCCT port patch 5467 and were refused before 6287,
# mitcad#6287). A run that stalls fails at once with the shell's steps still
# running, its trace and a stack sample (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.shell_notched_cup_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-notched-cup-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/shell-notched-cup-reported")
  set_tests_properties(cli.shell_notched_cup_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "shell notched cup reported: skipped")
  if(WIN32)
    set_property(TEST cli.shell_notched_cup_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
