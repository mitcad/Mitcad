# SPDX-License-Identifier: MIT
# The 2D drafting draw commands (mitcad#4740): the shared steps of
# tools/ui-drafting-draw-test.sh in the Qt frontend: every draw command
# typed, a circle's center snapped to an intersection.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-draw
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-draw-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-draw")
  set_tests_properties(app.ui-macos-drafting-draw PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
