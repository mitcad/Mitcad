# SPDX-License-Identifier: MIT
# A pattern's own scale about where the features start on their faces
# (`scale_about` contact, mitcad#5630) on the reporter's design of MitCad
# Cloud report #2155, found by its content id in cloud-2155/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (scale-about-contact-reported-test.py): a Rectangular Pattern of the hole
# with `scale` 0.7 and `scale_about` contact (Adjust and Identical) cuts
# every copy through the plate with its diameter scaled; without it the
# copies are scaled about the centre of mass as before; an extruded cut's
# scaled copies still start on its face (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.scale_about_contact_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/scale-about-contact-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/scale-about-contact-reported")
  set_tests_properties(cli.scale_about_contact_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "scale about contact reported: skipped")
endif()
