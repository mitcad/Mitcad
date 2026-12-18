# SPDX-License-Identifier: MIT
# The Slovak CAM stock is polotovar and a mill a frézka or fréza, not a
# magazine, a warehouse or a kitchen mincer (mitcad#5187). Reads the build's
# compiled catalogues (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_cam_stock_sk.cpp)
