# SPDX-License-Identifier: MIT
# The woods and panels in the class Wood (mitcad#1552, mitcad#1706,
# mitcad#3737): the shared steps of tools/ui-wood-materials-test.sh
# (tools/ui-scripts/wood-materials.mitcad-ui) in the Qt frontend, run by
# tools/ui-macos-wood-test.sh with a materials library of the test's own.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wood-materials
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" wood-materials
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-wood-materials")
  set_tests_properties(app.ui-macos-wood-materials PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
