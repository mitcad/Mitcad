# SPDX-License-Identifier: MIT
# The part grid's selected tile and search rows (mitcad#2727): plain Qt
# Widgets painted and laid out on the offscreen platform; mitcad#5613: the
# tiles' name lines and no-picture placeholder (Icons.cpp, in test_app);
# mitcad#5611: the Groups list's selected and current rows; mitcad#5851: a
# stored picture's light background see-through on the dark tile. The band's
# painter (WindowStyle, browser_roles.cmake) and Theme.cpp are in test_app
# already.
target_sources(test_app PRIVATE tests/part_grid_look.cpp library/PartGridLook.cpp library/PartGridLook.hpp)
