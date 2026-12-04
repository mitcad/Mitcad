# SPDX-License-Identifier: MIT
# The Docked panels' arrangement carried by Export Settings and Import
# Settings (mitcad#3258): taken from a customized window, kept without
# screens or Qt state, read back with unknown panels and invalid values
# passed over, given to another window: Qt Widgets on the offscreen
# platform.
target_sources(test_app PRIVATE tests/dock_layout_transfer.cpp framework/DockLayoutTransfer.cpp
               framework/DockLayoutTransfer.hpp)
