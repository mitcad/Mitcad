# SPDX-License-Identifier: MIT
# Edit Form's Transform (mitcad#5529): the shared steps of
# tools/ui-form-transform-test.sh and tools/ui-windows-form-transform-test.ps1
# in the Qt frontend: a face of a box cage turned and moved by its fields as
# one undo step that Undo Last Edit takes back whole, its arrows, rings and
# plane squares, and the XY square dragged.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-form-transform
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-form-transform-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-form-transform")
  set_tests_properties(app.ui-macos-form-transform PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
