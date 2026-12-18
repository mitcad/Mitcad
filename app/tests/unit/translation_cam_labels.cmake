# SPDX-License-Identifier: MIT
# CAM labels of tr, lv, lt and da read as what they are, and the texts that
# quote a label quote it as the label reads: the Turkish Free, Step Down,
# Grain and Post Process, the Latvian and Danish setup, the Lithuanian Stock
# to Leave (mitcad#5364). Reads the build's compiled catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_cam_labels.cpp)
