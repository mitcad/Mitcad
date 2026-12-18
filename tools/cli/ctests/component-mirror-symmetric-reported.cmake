# SPDX-License-Identifier: MIT
# Mirror of Components in the component's own plane of symmetry on the
# reporter's design of MitCad Cloud report #2092 (mitcad#5446), found by its
# content id in cloud-2092/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (component-mirror-symmetric-reported-test.py): opened as saved,
# each copy of the three Mirror of Components of lettering (XY, YZ, XZ) has
# bodies that are the mirror images of its source's (centres of mass,
# inertia and boxes), as the bodies of the three Mirror of Bodies are of
# theirs (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.component_mirror_symmetric_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/component-mirror-symmetric-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/component-mirror-symmetric-reported")
  set_tests_properties(cli.component_mirror_symmetric_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "component mirror symmetric reported: skipped")
endif()
