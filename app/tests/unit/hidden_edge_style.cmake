# SPDX-License-Identifier: MIT
# Preferences › Display › Hidden edge style (mitcad#3313): the ids, the
# default, saving, the windows' notifier and the settings transfer's group.
# Qt Core and the dash header's OCCT points (gp: TKMath).
target_sources(test_app PRIVATE tests/hidden_edge_style.cpp view/HiddenEdgeStylePreference.cpp
               view/HiddenEdgeStylePreference.hpp framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
target_link_libraries(test_app PRIVATE TKMath)
