# SPDX-License-Identifier: MIT
# Fillet and Chamfer on the edges of two bodies in one command (mitcad#3829):
# the shared steps of tools/ui-fillet-chamfer-bodies-test.sh in the Qt
# frontend: one OK adds a feature to each body as one undo step, a failure
# on the second body names it, Cancel adds nothing, an edit takes its own
# body only, save and reopen keep each feature.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-fillet-chamfer-bodies
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-fillet-chamfer-bodies-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-fillet-chamfer-bodies")
  set_tests_properties(app.ui-macos-fillet-chamfer-bodies PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
