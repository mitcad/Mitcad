# SPDX-License-Identifier: MIT
# The macOS Settings window over a full-screen design (mitcad#7289): when it
# is an auxiliary window of the design's window, attached and let go, on a
# system of the test's own. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/settings_full_screen.cpp framework/SettingsFullScreen.cpp
               framework/SettingsFullScreen.hpp framework/DesignWindows.cpp framework/DesignWindows.hpp)
