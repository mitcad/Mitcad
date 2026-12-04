# SPDX-License-Identifier: MIT
# A command input's hover in the 3D view (mitcad#3180): the input's colour,
# the view's Hover where it is under 3:1 against the hovered object's own
# colour, Hover darker or lighter where that is too (Theme.cpp is in
# test_app already).
target_sources(test_app PRIVATE tests/hover_contrast.cpp)
