# SPDX-License-Identifier: MIT
# The European grades of the bundled material dataset (mitcad#7235): the
# shared steps of tools/ui-european-materials-test.sh
# (tools/ui-scripts/european-materials.mitcad-ui) in the Qt frontend, run by
# tools/ui-macos-wood-test.sh with a materials library of the test's own.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-european-materials
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" european-materials
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-european-materials")
  set_tests_properties(app.ui-macos-european-materials PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
