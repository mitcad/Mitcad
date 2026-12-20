# SPDX-License-Identifier: MIT
# Mirror of Components of a component symmetric about none of its own planes
# on the reporter's design of GitHub mitcad/Mitcad#1760 (mitcad#5521), found
# by its content id in github-1760/ under MITCAD_MITCAD_REPORTED, with the
# real kernel (component-mirror-asymmetric-reported-test.py): opened as
# saved, Mirror1's copy stays the turned occurrence; edited, the copy is an
# occurrence of a new mirrored component whose body is the mirror image of
# the source's (centre of mass, inertia and box), as Mirror of Bodies makes
# it, follows the fillet's radius and stays when saved and opened again
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.component_mirror_asymmetric_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/component-mirror-asymmetric-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/component-mirror-asymmetric-reported")
  set_tests_properties(cli.component_mirror_asymmetric_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "component mirror asymmetric reported: skipped")
endif()
