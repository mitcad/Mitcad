# SPDX-License-Identifier: MIT
# A Variable Fillet 0 -> 1 -> 0 mm along each rim edge of the pointed oval
# pocket in the reporter's design of MitCad Cloud report #1383 (mitcad#3850,
# after mitcad#3798), found by its content id in cloud-1383/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (fillet-variable-zero-reported-test.py): previewed and added with Tangent
# Chain off, one valid solid that narrows to the oval's tips, recomputed
# after Mid Radius edits and after save and reopen (skipped without the
# design; the rebuilt case is cli.fillet_variable_zero_lens). Tangent Chain
# on takes in the 0.0177 mm pieces the design's sketch leaves at the tips
# and fails: the test's docstring says why.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_variable_zero_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-variable-zero-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-variable-zero-reported")
  set_tests_properties(cli.fillet_variable_zero_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet variable zero reported: skipped")
  if(WIN32)
    set_property(TEST cli.fillet_variable_zero_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
