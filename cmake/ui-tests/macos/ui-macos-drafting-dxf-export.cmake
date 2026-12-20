# SPDX-License-Identifier: MIT
# DXF with Model and Layouts (mitcad#4748): the shared steps of
# tools/ui-drafting-dxf-export-test.sh in the Qt frontend: a drawing read
# from a DXF file written back with its model space and its sheet as a
# layout, and read back the same.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dxf-export
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dxf-export-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dxf-export")
  set_tests_properties(app.ui-macos-drafting-dxf-export PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
