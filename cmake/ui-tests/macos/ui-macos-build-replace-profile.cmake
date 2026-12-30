# SPDX-License-Identifier: MIT
# Replace Component on a placed profile (mitcad#7465): the shared steps of
# tools/ui-build-replace-profile-test.sh
# (tools/ui-scripts/build-replace-profile.mitcad-ui) in the Qt frontend, run
# by tools/ui-macos-wood-test.sh with the library of tools/ui-wood-lib.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-build-replace-profile
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" build-replace-profile
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-build-replace-profile")
  set_tests_properties(app.ui-macos-build-replace-profile PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
