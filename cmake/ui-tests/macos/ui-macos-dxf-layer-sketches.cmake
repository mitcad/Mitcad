# SPDX-License-Identifier: MIT
# Insert DXF's One sketch per layer (mitcad#5748): the shared steps of
# tools/ui-dxf-layer-sketches-test.sh in the Qt frontend, a layered DXF
# drawing imported with One sketch per layer checked, a sketch named as each
# checked layer and one undo step for them.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-dxf-layer-sketches
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-dxf-layer-sketches-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-dxf-layer-sketches")
  set_tests_properties(app.ui-macos-dxf-layer-sketches PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
