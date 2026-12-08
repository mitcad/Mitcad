# SPDX-License-Identifier: MIT
# Plane Along Path with its Path picked in the view (mitcad#3700): two top
# edges of a block and two lines of a 2D sketch clicked in the view make one
# path each, marked at its ends; the plane saved on the two sketch curves
# opens for edit with them; the shared steps of
# tools/ui-plane-along-path-pick-test.sh and
# tools/ui-windows-plane-along-path-pick-test.ps1 in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-plane-along-path-pick
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-plane-along-path-pick-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-plane-along-path-pick")
  set_tests_properties(app.ui-macos-plane-along-path-pick PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
