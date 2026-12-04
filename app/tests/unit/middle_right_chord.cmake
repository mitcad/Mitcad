# SPDX-License-Identifier: MIT
# The middle and the right button together (mitcad#3138): the two-button
# drag, a right tap with the middle held, the context menu's right click:
# plain Qt Core.
target_sources(test_app PRIVATE tests/middle_right_chord.cpp view/MiddleRightChord.hpp)
