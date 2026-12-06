# SPDX-License-Identifier: MIT
# View › Turntable while an assembly plays (mitcad#3568): the shared steps of
# tools/ui-turntable-playback-test.sh in the Qt frontend, Floating and
# Docked: Animate Joint, a Joint panel's Animate, a Motion Study's and an
# exploded view's playback with the view turning on through them, each
# stopped by its own control while the other goes on.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-turntable-playback
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-turntable-playback-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-turntable-playback")
  set_tests_properties(app.ui-macos-turntable-playback PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
