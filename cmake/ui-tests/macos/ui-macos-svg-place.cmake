# SPDX-License-Identifier: MIT
# Insert SVG's placement panel by its handles (mitcad#5709, mitcad#5901,
# mitcad#5904): a corner and the middle's square dragged, OK in one undo
# step, the steps tools/ui-scripts/svg-place.mitcad-ui shares with
# app.ui-windows-svg-place, in the Qt frontend, in the Docked and the
# Floating layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-svg-place
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-svg-place-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-svg-place")
  set_tests_properties(app.ui-macos-svg-place PROPERTIES
    TIMEOUT 660 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
