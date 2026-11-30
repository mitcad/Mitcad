# SPDX-License-Identifier: MIT
# Each translated interface's start test (mitcad#2793, in place of the
# language walks), in its own process and with its own timeout: about 20 s.
# The commands are walked once, in English (ui-windows-command-walk.cmake).
get_property(mitcad_start_languages GLOBAL PROPERTY MITCAD_TRANSLATED_LANGUAGES)
foreach(mitcad_start_language IN LISTS mitcad_start_languages)
  set(mitcad_start_test "app.ui-windows-language-start-${mitcad_start_language}")
  add_test(NAME "${mitcad_start_test}"
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-language-start-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-language-start-${mitcad_start_language}"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>" -Language "${mitcad_start_language}")
  set_tests_properties("${mitcad_start_test}" PROPERTIES TIMEOUT 240)
endforeach()
