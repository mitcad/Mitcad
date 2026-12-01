# SPDX-License-Identifier: MIT
# The part grid's selected tile and search rows (mitcad#2727): plain Qt
# Widgets painted and laid out on the offscreen platform. The band's
# painter (WindowStyle, browser_roles.cmake) and Theme.cpp are in test_app
# already.
target_sources(test_app PRIVATE tests/part_grid_look.cpp library/PartGridLook.cpp library/PartGridLook.hpp)
