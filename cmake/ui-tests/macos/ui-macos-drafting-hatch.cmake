# SPDX-License-Identifier: MIT
# 2D drafting hatch by a picked point (mitcad#4746): the shared steps of
# tools/ui-drafting-hatch-test.sh in the Qt frontend: a click outside
# refused, a click between a rectangle and a circle hatching the rectangle
# with the circle as its island.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-hatch
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-hatch-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-hatch")
  set_tests_properties(app.ui-macos-drafting-hatch PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
