# SPDX-License-Identifier: MIT
# The menu entry that moves drawing views to another sheet (mitcad#7262):
# drawings/MoveToSheet. Qt Core, Gui and Widgets.
target_sources(test_app PRIVATE tests/move_to_sheet.cpp drawings/MoveToSheet.cpp drawings/MoveToSheet.hpp)
