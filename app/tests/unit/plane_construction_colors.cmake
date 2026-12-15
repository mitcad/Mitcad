# SPDX-License-Identifier: MIT
# Preferences › Display › Plane color and Preferences › Sketch ›
# Construction curve color (mitcad#4680): the defaults, saving, the
# windows' notifier, the outline drawn from the fill and the cursor's
# construction badge (framework/Cursors.cpp and Theme.cpp, already in
# test_app, read the construction colour from these sources).
target_sources(test_app PRIVATE tests/plane_construction_colors.cpp view/PlaneAndConstructionColors.cpp
               view/PlaneAndConstructionColors.hpp)
