# SPDX-License-Identifier: MIT
# The 3D mouse's Orbit center Selection (mitcad#4007): the selection's
# centre from its points and boxes, the kinds that take part, and the
# setting's names and save (gp_Pnt: TKMath; Qt Core).
target_sources(test_app PRIVATE tests/space_mouse_orbit_center.cpp view/SpaceMouseNavigation.hpp
               view/SpaceMouseOrbitCenter.hpp)
target_link_libraries(test_app PRIVATE TKMath)
