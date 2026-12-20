# SPDX-License-Identifier: MIT
# Plot to the system's printer (mitcad#4756): the shared steps of
# tools/ui-drafting-plot-test.sh in the Qt frontend: Plot typed on the
# drafting command line prints the current sheet, Print with All every
# sheet, each on its plot's paper, into PDF files (never a printer).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-plot
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-plot-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-plot")
  set_tests_properties(app.ui-macos-drafting-plot PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
