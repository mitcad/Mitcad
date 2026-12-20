# SPDX-License-Identifier: MIT
# Edit Spline of 2D drafting (mitcad#5220): the shared steps of
# tools/ui-drafting-spline-edit-test.sh in the Qt frontend: a fit point
# added and moved by its grip, the spline closed and converted to a
# polyline.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-spline-edit
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-spline-edit-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-spline-edit")
  set_tests_properties(app.ui-macos-drafting-spline-edit PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
