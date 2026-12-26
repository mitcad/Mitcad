# SPDX-License-Identifier: MIT
# Fine as the opposite of Coarse, a hole's fit and the Stock Detail menu's
# degree of detail, in every catalogue: never "good", "OK" or "the end"
# (mitcad#5195). Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_fine_coarse.cpp)
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")
