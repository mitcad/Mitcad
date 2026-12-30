# SPDX-License-Identifier: MIT
# Continuous lines of a sheet's 2D drafting are solid in the PDF, on the
# reporter's plate of MitCad Cloud report #2678 (mitcad#7743), found by its
# content id in cloud-2678/ under MITCAD_MITCAD_REPORTED
# (drafting-pdf-solid-reported-test.py): its outline, holes and dimensions
# stroked with no dash pattern on Sheet1 at 1:1 and Sheet2 at 1:2, all sheets
# in one file and each in its own, with Line Type ByLayer and Continuous; the
# center line in its own dashes, the title block's chain lines kept (skipped
# without the design; the writer's own case is in
# core/model-drawing/src/plot_tests.rs).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drafting_pdf_solid_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drafting-pdf-solid-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drafting-pdf-solid-reported")
  set_tests_properties(cli.drafting_pdf_solid_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "drafting pdf solid reported: skipped")
  if(WIN32)
    set_property(TEST cli.drafting_pdf_solid_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
