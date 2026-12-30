# SPDX-License-Identifier: MIT
# The timber frame panels' lines of members and splices in another language,
# their log forms in English (mitcad#7707). Reads the build's
# pseudo-language (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/timber_frame_texts.cpp build/TimberFrameTexts.cpp build/TimberFrameTexts.hpp)
