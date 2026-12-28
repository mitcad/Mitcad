# SPDX-License-Identifier: MIT
# Check every shipped interface language (one start each: the start's checks
# and the language's own steps) and the test-only pseudo-language (two
# starts, one a layout).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  get_property(mitcad_language_codes GLOBAL PROPERTY MITCAD_TRANSLATED_LANGUAGES)
  foreach(mitcad_language_code IN LISTS mitcad_language_codes ITEMS xx)
    set(mitcad_language_test "app.ui-macos-language-${mitcad_language_code}")
    add_test(NAME "${mitcad_language_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-language-test.sh"
              "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-language-${mitcad_language_code}" "${mitcad_language_code}")
    set_tests_properties("${mitcad_language_test}" PROPERTIES
      TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
    if(mitcad_language_code STREQUAL "xx")
      set_tests_properties("${mitcad_language_test}" PROPERTIES TIMEOUT 420)
      set_property(TEST "${mitcad_language_test}" APPEND PROPERTY ENVIRONMENT
        "MITCAD_TEST_TRANSLATIONS_DIR=${CMAKE_BINARY_DIR}/translations")
    endif()
  endforeach()
endif()
