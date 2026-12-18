# SPDX-License-Identifier: MIT
# Open dialogs and windows placed again when the screens change
# (mitcad#5442): plain Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/screen_changes.cpp framework/ScreenChanges.cpp framework/ScreenChanges.hpp
               framework/FitToScreen.cpp framework/FitToScreen.hpp)
