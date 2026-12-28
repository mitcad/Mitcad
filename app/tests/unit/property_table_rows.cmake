# SPDX-License-Identifier: MIT
# Several rows of the Property Sets window's table (mitcad#7004): Ctrl+click,
# Shift+click, the double-click on one of them, the Delete key and typing a
# name (browser/PropertyTable.hpp, header only); Qt Widgets on the offscreen
# platform. What the header uses is in test_app already
# (property_table_band.cmake).
target_sources(test_app PRIVATE tests/property_table_rows.cpp)
