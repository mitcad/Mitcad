# SPDX-License-Identifier: MIT
# Command names and glossary terms the tooltip review of the Danish,
# Swedish, Dutch, Slovak, Slovenian, Lithuanian, Latvian and Estonian
# catalogues found wrong, said for what they are in every context that
# shows them (mitcad#5151). Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_review_names.cpp)
