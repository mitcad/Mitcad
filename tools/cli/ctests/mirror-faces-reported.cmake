# SPDX-License-Identifier: MIT
# Mirror of faces and of features (mitcad#4409) on the reporter's design of
# MitCad Cloud report #1702, found by its content id in cloud-1702/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (mirror-faces-reported-test.py): Mirror of the faces a tapering cut left
# on a body, across a construction plane and an origin plane, Adjust and
# Identical, builds or is refused in words that name what to use instead,
# never in the kernel's terms; Mirror of the loft's feature builds a body
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.mirror_faces_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mirror-faces-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mirror-faces-reported")
  set_tests_properties(cli.mirror_faces_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "mirror faces reported: skipped")
endif()
