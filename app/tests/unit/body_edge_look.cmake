# SPDX-License-Identifier: MIT
# Preferences › Display › Body edge color and Body edge width (mitcad#3839):
# the ids, the defaults, the widths at several pixel ratios, saving and the
# windows' notifier. Qt Core and Gui (the Edge role's colour,
# framework/Theme.cpp, is in test_app already).
target_sources(test_app PRIVATE tests/body_edge_look.cpp view/BodyEdgeLook.cpp view/BodyEdgeLook.hpp)
