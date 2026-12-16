# SPDX-License-Identifier: MIT
# Command tooltips and the CAM, weld and Build terms of the Danish, Swedish,
# Dutch, Slovak, Slovenian, Lithuanian, Latvian and Estonian catalogues
# said for what they are, not for another sense of their English words
# (mitcad#5146). Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_command_tooltips.cpp)
