# SPDX-License-Identifier: MIT
# The Stock Detail advice names the menu as every catalogue shows it, and the
# Turkish Rolled is a rolled form (mitcad#5198). Reads the build's compiled
# catalogues (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_cam_stock_detail.cpp)
