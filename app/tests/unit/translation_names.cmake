# SPDX-License-Identifier: MIT
# Turning operations, the Render workspace's shots, the web and the machine
# elements named for what they are in the languages that named them
# otherwise (mitcad#4876). Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_names.cpp)
