# SPDX-License-Identifier: MIT
# Mirror of Components on the reporter's design of MitCad Cloud report #1970
# (mitcad#5135), found by its content id in cloud-1970/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (component-mirror-reported-test.py): opened as saved, Mirror2's copy keeps
# its place; edited, it fills the box of the mirror image of the source's
# letters (x negated, the same y and z), and stays there when saved and
# opened again (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.component_mirror_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/component-mirror-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/component-mirror-reported")
  set_tests_properties(cli.component_mirror_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "component mirror reported: skipped")
endif()
