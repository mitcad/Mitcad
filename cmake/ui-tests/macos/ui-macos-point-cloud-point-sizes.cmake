# SPDX-License-Identifier: MIT
# A point cloud's point sizes in the framebuffer (mitcad#3761): the shared
# steps of tools/ui-point-cloud-point-sizes-test.sh in the Qt frontend at
# the screen's own device pixel ratio and twice it, the renderer given 1,
# 0.5 and 2 framebuffer pixels; a 1-pixel point lights a device pixel, the
# rest is a record with the view's frames.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-point-cloud-point-sizes
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-point-cloud-point-sizes-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-point-cloud-point-sizes")
  set_tests_properties(app.ui-macos-point-cloud-point-sizes PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
