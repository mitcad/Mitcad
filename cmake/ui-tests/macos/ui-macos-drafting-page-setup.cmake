# SPDX-License-Identifier: MIT
# Page setup in the sheet's panel (mitcad#5225): the shared steps of
# tools/ui-drafting-page-setup-test.sh in the Qt frontend: a sheet's Plot
# Style Table chosen as monochrome.ctb in its panel, and the sheet's red
# line plotted black in the PDF Export Drawing writes.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-page-setup
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-page-setup-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-page-setup")
  set_tests_properties(app.ui-macos-drafting-page-setup PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
