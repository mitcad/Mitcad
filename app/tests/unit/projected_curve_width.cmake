# SPDX-License-Identifier: MIT
# Preferences › Sketch › Projected line width (mitcad#4536): the setting's
# load and save and the widths, Qt Core only.
target_sources(test_app PRIVATE tests/projected_curve_width.cpp view/ProjectedCurveWidth.cpp
               view/ProjectedCurveWidth.hpp)
