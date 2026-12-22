# SPDX-License-Identifier: MIT
# Preferences › Display › Body edge color and Body edge width (mitcad#3839)
# and Ignore body appearances in wireframe styles (mitcad#5819): the ids,
# the defaults, the widths at several pixel ratios, the toggle and when it
# applies, saving, the windows' notifier and the settings transfer's group.
# Qt Core and Gui (the Edge role's colour, framework/Theme.cpp, is in
# test_app already).
target_sources(test_app PRIVATE tests/body_edge_look.cpp view/BodyEdgeLook.cpp view/BodyEdgeLook.hpp
               framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
