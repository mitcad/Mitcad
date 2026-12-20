# SPDX-License-Identifier: MIT
# DXF with Model and Layouts in a DXF version chosen (mitcad#5131): the
# shared steps of tools/ui-drafting-dxf-version-test.sh in the Qt frontend:
# an R2018 drawing written in its own version and in R2000 chosen in the
# save dialog's file types, each read back in its version.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dxf-version
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dxf-version-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dxf-version")
  set_tests_properties(app.ui-macos-drafting-dxf-version PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
