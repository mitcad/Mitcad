# SPDX-License-Identifier: MIT
# The reported one-body lattice of GitHub mitcad/Mitcad#2114 (mitcad#8099),
# found by its archive's content id in github-2114/ under
# MITCAD_MITCAD_REPORTED, on the real kernel
# (simulation-self-contact-reported-test.py): its nonlinear study takes the
# body in a contact with itself, the start of its load is solved on a coarser
# mesh, and the contact's results are there (skipped without the design). It
# ends itself before the TIMEOUT and says how far the solve was.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_self_contact_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-self-contact-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-self-contact-reported")
  set_tests_properties(cli.simulation_self_contact_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "simulation self contact reported: skipped")
endif()
