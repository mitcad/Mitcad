# SPDX-License-Identifier: MIT
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  # The macOS UI test library's picture of the screen at a test's own
  # failure (mitcad#5743), with stand-ins for the app and screencapture: no
  # window opens and the screen is not read.
  add_test(NAME repo.macos-ui-fail-picture
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/check-ui-macos-fail.sh"
            "${CMAKE_BINARY_DIR}/ui-macos-fail-self-test")
  set_tests_properties(repo.macos-ui-fail-picture PROPERTIES TIMEOUT 120)
endif()
