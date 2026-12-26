# SPDX-License-Identifier: MIT
# A hole's Normal fit, the medium one between Fine and Coarse, told apart
# from the Normal direction in every catalogue and never a word for the
# normal vector (mitcad#5197). Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_normal_fit.cpp)
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")
