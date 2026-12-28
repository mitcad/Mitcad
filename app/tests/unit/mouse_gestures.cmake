# SPDX-License-Identifier: MIT
# Mouse gestures (mitcad#3225): the gesture's keys in each navigation
# scheme, a gesture from its press to its release, Preferences ›
# Navigation's Mouse Gestures tab and the guide drawn during the drag.
target_sources(test_app PRIVATE tests/mouse_gestures.cpp view/MouseGestures.hpp view/MouseGestureGuide.cpp
                                view/MouseGestureGuide.hpp)
