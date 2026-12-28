# SPDX-License-Identifier: MIT
# The wheel ignored during a 3D mouse motion and its quiet time, and the cap's
# deflection (mitcad#1981; plain C++ and Qt Core).
target_sources(test_app PRIVATE tests/space_mouse_wheel.cpp view/SpaceMouseNavigation.hpp
               view/SpaceMouseWheelGuard.hpp)
