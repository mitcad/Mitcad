# SPDX-License-Identifier: MIT
# What a screen check of the main window says (mitcad#7299): not presented,
# or unknown while other windows are in front of it (platform/ScreenVerdict.hpp).
target_sources(test_app PRIVATE tests/screen_verdict.cpp platform/ScreenVerdict.hpp)
