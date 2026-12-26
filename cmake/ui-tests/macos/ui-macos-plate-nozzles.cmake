# SPDX-License-Identifier: MIT
# Nozzle assignments per plate (mitcad#6676), the Linux test's shared input
# script in Qt, light and dark: a project's assignments imported onto the
# plate chosen, changed, undone and cleared in Plate Settings, two plates sent
# with their own.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-plate-nozzles
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-plate-nozzles-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-plate-nozzles")
  set_tests_properties(app.ui-macos-plate-nozzles PROPERTIES TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
