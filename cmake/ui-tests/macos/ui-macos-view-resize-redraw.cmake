# SPDX-License-Identifier: MIT
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  # The 3D view drawn again in full after each window resize and still
  # answering afterwards, in the Floating and the Docked layout
  # (mitcad#2967): the driver script shared with the Linux and Windows
  # tests, Qt frontend; on macOS a resize keeps the view's samples.
  add_test(NAME app.ui-macos-view-resize-redraw
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-view-resize-redraw-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-view-resize-redraw")
  set_tests_properties(app.ui-macos-view-resize-redraw PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
