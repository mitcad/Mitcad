# SPDX-License-Identifier: MIT
# A hidden Browser row's faded icon (mitcad#4126): a BrowserPanel's shown and
# hidden body rows painted by their delegate in the Docked and the Floating
# layout, on the light and the dark theme, and the History list's rows kept
# whole. Qt Widgets on the offscreen platform; the panel, the chrome style
# and the panels' row style come with tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_hidden_icon.cpp)
