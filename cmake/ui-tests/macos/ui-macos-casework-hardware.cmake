# SPDX-License-Identifier: MIT
# Casework's Hinges and Drawer Slides (mitcad#2604, mitcad#3737): the shared
# steps of tools/ui-casework-hardware-test.sh
# (tools/ui-scripts/casework-hardware.mitcad-ui) in the Qt frontend, run by
# tools/ui-macos-wood-test.sh with the library of tools/ui-wood-lib.sh,
# fetched from a local git repository.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-casework-hardware
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" casework-hardware
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-casework-hardware")
  set_tests_properties(app.ui-macos-casework-hardware PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
