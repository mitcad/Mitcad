# SPDX-License-Identifier: MIT
# File > Open of a .dwg with 2D content (mitcad#4752): the shared steps of
# tools/ui-drafting-dwg-open-test.sh in the Qt frontend: the DWG reader's
# 2D test drawing opened as a design with its drawing, whose Model tab
# draws a proxy entity's graphics and a multileader.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dwg-open
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dwg-open-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dwg-open")
  set_tests_properties(app.ui-macos-drafting-dwg-open PROPERTIES
    TIMEOUT 400 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
