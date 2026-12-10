# SPDX-License-Identifier: MIT
# The tooltips of the 3D view (mitcad#4105): kept on the hovered item, closed
# off it, letting the pointer through to the view: plain Qt Widgets.
target_sources(test_app PRIVATE tests/view_tooltip.cpp view/ViewToolTip.cpp view/ViewToolTip.hpp)
