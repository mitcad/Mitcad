# SPDX-License-Identifier: MIT
# Project Sketch Again from the Timeline's and the Browser's menus
# (mitcad#4799): sketch mode opens on the sketch and the panel starts in it
# with the curves added; OK, one Undo, Cancel, and a later sketch refused
# as the replacement, Floating and Docked. The shared steps of
# tools/ui-project-sketch-again-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-project-sketch-again
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-project-sketch-again-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-project-sketch-again")
  set_tests_properties(app.ui-macos-project-sketch-again PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
