# SPDX-License-Identifier: MIT
# Command names of the Danish, Swedish, Dutch, Slovak, Slovenian,
# Lithuanian, Latvian and Estonian catalogues named for what the commands
# do, not for another sense of their English words (mitcad#5062). Reads
# the build's compiled catalogues (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_command_names.cpp)
