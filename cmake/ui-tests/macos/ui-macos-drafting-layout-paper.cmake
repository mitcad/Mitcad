# SPDX-License-Identifier: MIT
# A DXF layout's paper size (mitcad#5032): the shared steps of
# tools/ui-drafting-layout-paper-test.sh in the Qt frontend: a drawing read
# from a DXF file opens on a sheet of its layout's paper size, and a sheet
# made another size is written as its layout's paper and read back so.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-layout-paper
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-layout-paper-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-layout-paper")
  set_tests_properties(app.ui-macos-drafting-layout-paper PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
