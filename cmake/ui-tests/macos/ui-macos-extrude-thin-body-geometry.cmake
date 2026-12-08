# SPDX-License-Identifier: MIT
# Thin Extrude of body geometry (mitcad#3535): the shared steps of
# tools/ui-extrude-thin-body-geometry-test.sh in the Qt frontend, a top
# face carried into Thin Extrude and two edges of another block's top.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-extrude-thin-body-geometry
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-extrude-thin-body-geometry-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-extrude-thin-body-geometry")
  set_tests_properties(app.ui-macos-extrude-thin-body-geometry PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
