# SPDX-License-Identifier: MIT
# Thread Location on a thread over the whole face (mitcad#6672): the shared
# steps of tools/ui-thread-location-test.sh in the Qt frontend, Low End kept
# with Full Length on, on a shaft and in a through bore, in the preview,
# after OK, saved, opened again and edited.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-thread-location
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-thread-location-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-thread-location")
  set_tests_properties(app.ui-macos-thread-location PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
