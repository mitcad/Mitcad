# SPDX-License-Identifier: MIT
# Walk each translated interface in its own process and with its own timeout.
get_property(mitcad_walk_languages GLOBAL PROPERTY MITCAD_TRANSLATED_LANGUAGES)
foreach(mitcad_walk_language IN LISTS mitcad_walk_languages)
  set(mitcad_walk_test "app.ui-windows-language-walk-${mitcad_walk_language}")
  add_test(NAME "${mitcad_walk_test}"
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-language-walk-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-language-walk-${mitcad_walk_language}"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>" -Language "${mitcad_walk_language}")
  set_tests_properties("${mitcad_walk_test}" PROPERTIES TIMEOUT 1850)
endforeach()
