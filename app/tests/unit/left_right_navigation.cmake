# SPDX-License-Identifier: MIT
# The left and the right button held together and dragged (mitcad#3864):
# either press order, either release order, a button still held going up
# without a click or a menu, a cut-off drag; the row in every scheme and
# preset, saved and loaded, and on the Preferences page and its guide.
target_sources(test_app PRIVATE tests/left_right_navigation.cpp view/LeftRightChord.hpp)
