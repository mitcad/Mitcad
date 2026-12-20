# SPDX-License-Identifier: MIT
# The Property Sets window's selected row as the accent's band (mitcad#5606):
# its table (browser/PropertyTable.hpp, header only) with a level's, a set's
# and a property's row selected, on a palette whose highlight is pure red
# and on a style with its own selection colours; Qt Widgets on the offscreen
# platform. The band's painter (WindowStyle, browser_roles.cmake), the
# application's style (icon_size_style.cmake) and the theme's colours are in
# test_app already.
target_sources(test_app PRIVATE tests/property_table_band.cpp browser/PropertyTable.hpp)
