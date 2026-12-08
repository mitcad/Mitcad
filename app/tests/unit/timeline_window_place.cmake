# SPDX-License-Identifier: MIT
# The Floating layout's Timeline in a window of its own at the next start
# (mitcad#3663): kept on its connected screen (tiled or maximized too),
# moved onto the design window's screen when its screen is gone or it is
# half off it: plain Qt Core and Gui.
target_sources(test_app PRIVATE tests/timeline_window_place.cpp browser/TimelineWindowPlace.hpp
               framework/WindowPlace.cpp framework/WindowPlace.hpp)
