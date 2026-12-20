# SPDX-License-Identifier: MIT
# 2D drafting modify commands on a drawing's sheet (mitcad#4742): Offset,
# Trim and Fillet, each object picked by a click on it, through the shared
# steps of tools/ui-scripts/drafting-modify-geometry.mitcad-ui.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-modify-geometry
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-modify-geometry-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-modify-geometry")
  set_tests_properties(app.ui-macos-drafting-modify-geometry PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
