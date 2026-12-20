# SPDX-License-Identifier: MIT
# Recover of a damaged DXF file (mitcad#5229): the shared steps of
# tools/ui-drafting-recover-test.sh in the Qt frontend: a synthetic plate
# cut inside its circle refused by File › Open, Recover offered and taken,
# the new design's drawing holding the two lines, drawn on its Model tab.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-recover
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-recover-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-recover")
  set_tests_properties(app.ui-macos-drafting-recover PROPERTIES
    TIMEOUT 400 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
