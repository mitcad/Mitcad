# SPDX-License-Identifier: MIT
# The accent whatever the platform's highlight is (mitcad#5565): a palette
# with an orange highlight polished by the application's style and set as a
# widget class's, and a menu's highlighted row as the accent's band; Qt
# Widgets on the offscreen platform. IconSizeStyle (icon_size_style.cmake),
# the band's painter in WindowStyle (browser_roles.cmake) and the theme's
# colours (Theme.cpp) are in test_app already.
target_sources(test_app PRIVATE tests/accent_highlight.cpp)
