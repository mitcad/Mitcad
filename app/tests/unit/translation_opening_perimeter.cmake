# SPDX-License-Identifier: MIT
# A closed opening's measure in Check Geometry is its perimeter in every
# catalogue; in Vietnamese its row in the result, the bearing's Flange apart
# from the sheet-metal one, and the terms of the bearing, the pulley, the
# keyway, the linear component and the library's search (mitcad#7057); the
# library search's example in every catalogue and a small edge's length in
# Latvian (mitcad#7058). Reads the build's compiled catalogues (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_opening_perimeter.cpp commands/CheckGeometry.cpp
               commands/CheckGeometry.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp)
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")
