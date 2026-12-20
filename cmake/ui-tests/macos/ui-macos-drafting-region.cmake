# SPDX-License-Identifier: MIT
# Boundary, Region, Subtract and Area of 2D drafting (mitcad#5218): the
# shared steps of tools/ui-drafting-region-test.sh in the Qt frontend:
# regions of a frame's area and its island, regions of two circles, the
# small one subtracted from the big one, the result's area.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-region
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-region-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-region")
  set_tests_properties(app.ui-macos-drafting-region PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
