# SPDX-License-Identifier: MIT
# The CAM and cut-list texts of da, et, lt, lv, nl, sl, sv and tr name the
# stock with the glossary's word, not a warehouse or supply, and the Swedish
# Git text about another history keeps one word for the repository
# (mitcad#5354). Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_cam_stock_words.cpp)
