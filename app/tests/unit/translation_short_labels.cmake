# SPDX-License-Identifier: MIT
# Toolbar short labels of the Danish, Swedish, Dutch, Slovak, Slovenian,
# Lithuanian, Latvian and Estonian catalogues in the terms of the
# commands' corrected names (mitcad#5093, after mitcad#5062). Reads the
# build's compiled catalogues (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_short_labels.cpp)
