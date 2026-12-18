# SPDX-License-Identifier: MIT
# A view's Pitch, Yaw and Roll (mitcad#5476, Edit Named View…): OCCT's
# vectors only (gp: TKMath).
target_sources(test_app PRIVATE tests/view_angles.cpp view/ViewAngles.hpp)
target_link_libraries(test_app PRIVATE TKMath)
