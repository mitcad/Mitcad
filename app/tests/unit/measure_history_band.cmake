# SPDX-License-Identifier: MIT
# Measure's History list's selected and hovered rows as rounded, inset bands
# (mitcad#5668): a list styled as MeasureHistoryView styles its rows
# (stylePanelListRows), on the light and dark palettes with a red highlight,
# under Qt's portable style; Qt Widgets on the offscreen platform. The
# rows' painter (WindowStyle, browser_roles.cmake), the application's style
# (icon_size_style.cmake) and the theme's colours are in test_app already.
target_sources(test_app PRIVATE tests/measure_history_band.cpp)
