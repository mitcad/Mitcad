# SPDX-License-Identifier: MIT
# Where the Simulate workspace's labels and legend go over the 3D view
# (mitcad#6074): a label's side of its point, and the legend clear of the
# Browser's rows and the navigation bar: plain Qt.
target_sources(test_app PRIVATE tests/view_label_place.cpp view/ViewLabelPlace.cpp view/ViewLabelPlace.hpp)
