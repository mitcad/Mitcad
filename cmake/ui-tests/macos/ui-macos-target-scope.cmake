# SPDX-License-Identifier: MIT
# An operation's target bodies in a row of their own (mitcad#3545): the
# shared steps of tools/ui-target-scope-test.sh in the Qt frontend, then
# the targets by their Browser names (mitcad#3823): two app runs of up to
# 300 s each.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-target-scope
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-target-scope-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-target-scope")
  set_tests_properties(app.ui-macos-target-scope PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
