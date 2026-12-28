# SPDX-License-Identifier: MIT
# The group's choice read from and written to the settings, its order and
# tooltips: Qt Core and Gui.
target_sources(test_app PRIVATE tests/quick_access.cpp framework/QuickAccess.cpp framework/QuickAccess.hpp
               files/FileCommands.cpp files/FileCommands.hpp framework/CommandLayout.cpp framework/CommandLayout.hpp)
