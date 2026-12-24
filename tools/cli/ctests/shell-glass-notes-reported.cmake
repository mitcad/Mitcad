# SPDX-License-Identifier: MIT
# The Shell's warnings on the reporter's glass of mitcad#6130 (MitCad Cloud
# report #2353), the design in cloud-2353/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (shell-glass-notes-reported-test.py): the panel's Shell
# previewed warns with the reporter's two lines, word for word, which
# app/tests/model_messages.cpp translates (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.shell_glass_notes_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-glass-notes-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/shell-glass-notes-reported")
  set_tests_properties(cli.shell_glass_notes_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "shell glass notes reported: skipped")
  if(WIN32)
    set_property(TEST cli.shell_glass_notes_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
