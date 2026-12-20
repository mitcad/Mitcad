# SPDX-License-Identifier: MIT
# 2D drafting: a dynamic block reference's own grips (mitcad#5230): the
# shared steps of tools/ui-drafting-dynamic-grips-test.sh in the Qt
# frontend: a door read from a DXF file, its width grip dragged, its lookup
# grip's choice taken and its flip grip clicked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dynamic-grips
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dynamic-grips-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dynamic-grips")
  set_tests_properties(app.ui-macos-drafting-dynamic-grips PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
