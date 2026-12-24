# SPDX-License-Identifier: MIT
# Shell of the reporter's combined body of mitcad#5367 (MitCad Cloud
# feedback #2038), its four designs found by their content ids in
# cloud-2038/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-combined-joint-reported-test.py), one test per design: the plate's
# bottom and the tube's round end removed, Inside 1 and 2 mm, Rounded and
# Sharp: built into one valid solid with both openings clear, or refused in
# words with the faces that stop it placed (skipped without the design). The
# shell's trace only with MITCAD_SHELL_REPORTED_TRACE=1; of v5's and v6's
# Sharp 2 mm the steps of a second or more, and what the shell did not work
# out twice (mitcad#6070).
#
# Registered: v4, v5 and v6, where the shell is refused in words with the
# faces that stop it painted (v4's Rounded refusals painted since the third
# round of mitcad#5367), and v4's Rounded 1 and 2 mm walls must build (port
# patch 5367). Not yet registered (run by hand with --part): v4b,
# which ran past the time limit; it joins the list once its shell is done
# within it (mitcad#5367; its Rounded 1 mm is done in 11 s since).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part v4 v5 v6)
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
  # One case alone, timed and cut after its budget, with the shell's trace
  # and its shapes dumped into <name>-dump (the kernel's input first, then
  # what it built): records where the time goes and the body for the OCCT
  # lab; never fails on the shell's outcome or time (mitcad#5367). v4b's
  # Rounded 1 mm (it ran past the time limit before) and Sharp 1 mm (whether
  # v4b can join the list above), v4's Rounded 1 mm (the kernel's wall with
  # one broken edge before the patch's second round: its input for the lab),
  # and v5's and v6's Rounded 1 mm (their kernel inputs for the lab: the
  # crescent slivers beside the ball). Each in a work folder of its own,
  # apart from the tests above.
  foreach(probe "v4b_timed:v4b:900:rounded" "v4b_timed_sharp:v4b:600:sharp" "v4_timed:v4:600:rounded"
                "v5_timed:v5:600:rounded" "v6_timed:v6:600:rounded")
    string(REPLACE ":" ";" probe "${probe}")
    list(GET probe 0 name)
    list(GET probe 1 part)
    list(GET probe 2 budget)
    list(GET probe 3 joins)
    set(sharp "")
    if(joins STREQUAL "sharp")
      set(sharp "--sharp")
    endif()
    add_test(NAME cli.shell_combined_joint_reported_${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-combined-joint-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/shell-combined-joint-reported-${name}"
              --part ${part} --timed 1 --budget ${budget} ${sharp}
              --dump "${CMAKE_CURRENT_BINARY_DIR}/shell-combined-joint-reported/${name}-dump")
    set_tests_properties(cli.shell_combined_joint_reported_${name} PROPERTIES TIMEOUT 1200
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "shell combined joint reported: skipped")
    if(WIN32)
      set_property(TEST cli.shell_combined_joint_reported_${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
