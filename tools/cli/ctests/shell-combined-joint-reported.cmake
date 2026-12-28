# SPDX-License-Identifier: MIT
# Shell of the reporter's combined body of mitcad#5367 (MitCad Cloud
# feedback #2038), its four designs found by their content ids in
# cloud-2038/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-combined-joint-reported-test.py), one test per design: the plate's
# bottom and the tube's round end removed, Inside 1 and 2 mm, Rounded and
# Sharp: built into one valid solid with both openings clear, or refused in
# words with the faces that stop it placed (skipped without the design). The
# Rounded walls, 1 and 2 mm, of all four must build (port patch 5367, and
# the edges that turn from convex to concave split,
# geometry/src/changing_edges.hpp). The shell's trace only with
# MITCAD_SHELL_REPORTED_TRACE=1; of v5's and v6's Sharp 2 mm the steps of a
# second or more, and what the shell did not work out twice (mitcad#6070).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part v4 v4b v5 v6)
    add_test(NAME cli.shell_combined_joint_reported_${part}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-combined-joint-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/shell-combined-joint-reported"
              --part ${part})
    set_tests_properties(cli.shell_combined_joint_reported_${part} PROPERTIES TIMEOUT 1800
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "shell combined joint reported: skipped")
    if(WIN32)
      set_property(TEST cli.shell_combined_joint_reported_${part} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
