# SPDX-License-Identifier: MIT
# The part grid's selected tile and search row (mitcad#2727): plain Qt
# Widgets painted and laid out on the offscreen platform; mitcad#5613: the
# tiles' name lines; mitcad#5851: a stored picture's light background
# see-through on the dark tile; mitcad#7929: the filters. The band's painter
# (WindowStyle, browser_roles.cmake), Icons.cpp and Theme.cpp are in test_app
# already.
target_sources(test_app PRIVATE tests/part_grid_look.cpp library/PartGridLook.cpp library/PartGridLook.hpp
               library/PartFilters.cpp library/PartFilters.hpp
               framework/FlowLayout.cpp framework/FlowLayout.hpp framework/UiSizes.cpp framework/UiSizes.hpp)
