# SPDX-License-Identifier: MIT
# Extend's negative Distance and its Extent To Object (mitcad#3735): the
# shared steps of tools/ui-extend-setback-to-test.sh in the Qt frontend, a
# setback, To Object up to a sketch curve and a face, the target moved, an
# invalid target refused in words, saved and opened again.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-extend-setback-to
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-extend-setback-to-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-extend-setback-to")
  set_tests_properties(app.ui-macos-extend-setback-to PROPERTIES
    TIMEOUT 700 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
