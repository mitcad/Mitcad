# SPDX-License-Identifier: MIT
# One Open and one Save As (mitcad#2628): Open…'s and Save As…'s places
# and choices on the offscreen platform, Open Recent's entries and kinds.
target_sources(test_app PRIVATE tests/place_dialogs.cpp files/PlaceDialogs.cpp files/PlaceDialogs.hpp
               files/RecentEntries.cpp files/RecentEntries.hpp)
