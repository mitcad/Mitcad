# SPDX-License-Identifier: MIT
# The Sketch Palette's solve notices and warnings in the interface language
# (mitcad#5922): the partly redundant notice and a warning through the
# build's Finnish, Japanese and pseudo-language catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR), compared in English first. The model's
# messages (model_messages.cmake), browser/FeatureStatus.cpp
# (feature_status.cmake) and framework/NoticeLevel.cpp (notice_level.cmake)
# are in test_app already.
target_sources(test_app PRIVATE tests/palette_texts.cpp sketch/PaletteTexts.cpp sketch/PaletteTexts.hpp)
