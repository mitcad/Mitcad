# SPDX-License-Identifier: MIT
# A Sweep of an airfoil between a straight path and one curved guide rail that
# meet at the wing's tip (mitcad#7388), on the reporter's design of GitHub
# #2018, found by its content id in github-2018/ under MITCAD_MITCAD_REPORTED,
# with the real kernel (sweep-shared-tip-reported-test.py): with the reported
# picks it previews and builds one valid solid at Distance 1 (to the tip) and
# at 0.9999 (to a small flat end), its volume and sections those of the
# airfoil scaled between the two curves, the same after an edit, a recompute
# and when saved and opened again (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sweep_shared_tip_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sweep-shared-tip-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sweep-shared-tip-reported")
  set_tests_properties(cli.sweep_shared_tip_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sweep shared tip reported: skipped")
endif()
