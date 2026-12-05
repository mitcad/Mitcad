# SPDX-License-Identifier: MIT
# The orientation cube's place (mitcad#3347): the saved text, the square at a
# place, its resolution against the free area and the cards (clamping, the
# move off a card, no room), the drag's snap, the drop's place, the part of
# the view beside a moved cube and the setting with its notifier.
target_sources(test_app PRIVATE tests/cube_place.cpp view/CubePlace.cpp view/CubePlace.hpp)
