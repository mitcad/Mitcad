# SPDX-License-Identifier: MIT
# One English word, two meanings, told apart in every catalogue; the limits'
# numbers and the licence identifiers kept (mitcad#4598). Reads the build's
# compiled catalogues (MITCAD_TEST_TRANSLATIONS_DIR); the short labels and
# the welds list look their texts up as the application does.
target_sources(test_app PRIVATE tests/translation_meanings.cpp framework/RibbonLabels.cpp framework/RibbonLabels.hpp
               build/ListTables.cpp build/ListTables.hpp build/CutListTables.cpp build/CutListTables.hpp
               build/TimberSections.cpp build/TimberSections.hpp framework/LengthUnits.cpp
               framework/LengthUnits.hpp)
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")
