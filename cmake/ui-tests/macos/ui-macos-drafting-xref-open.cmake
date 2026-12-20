# SPDX-License-Identifier: MIT
# External references loaded when a DXF file opens (mitcad#5192): the
# shared steps of tools/ui-drafting-xref-open-test.sh in the Qt frontend:
# one reference loaded from its file, one not found and said in words.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-xref-open
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-xref-open-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-xref-open")
  set_tests_properties(app.ui-macos-drafting-xref-open PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
