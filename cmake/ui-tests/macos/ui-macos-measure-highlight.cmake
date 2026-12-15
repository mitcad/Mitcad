# SPDX-License-Identifier: MIT
# Measure's highlighted result row on the shared Qt panel (mitcad#4780): a
# callout row hovered in the view lights its panel row in HoverFill and
# Text of the theme, light and dark and across a theme change, in the
# Floating and the Docked layout, at a wide and a narrow panel; pictures in
# ui-macos-measure-highlight/shots.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-measure-highlight
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-measure-highlight-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-measure-highlight")
  set_tests_properties(app.ui-macos-measure-highlight PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
