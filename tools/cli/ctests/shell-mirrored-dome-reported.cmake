# SPDX-License-Identifier: MIT
# Shell on the reporter's mirrored, rounded dome (mitcad#7287, MitCad Cloud
# report #2563), found by its content id in cloud-2563/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-mirrored-dome-reported-test.py): the bottom open, 2 mm inside,
# Rounded and Sharp each previewed and committed, saved and opened again: one
# valid solid each, the outside as it was, the wall 2 mm thick; the shell ran
# into the kernel's time limit of 300 s (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.shell_mirrored_dome_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-mirrored-dome-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/shell-mirrored-dome-reported")
  set_tests_properties(cli.shell_mirrored_dome_reported PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "shell mirrored dome reported: skipped")
  if(WIN32)
    set_property(TEST cli.shell_mirrored_dome_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
