# SPDX-License-Identifier: MIT
# A check box's row on a tool card whose rows are under their labels, and
# back on a wide one (mitcad#6893): plain Qt Widgets.
target_sources(test_app PRIVATE tests/check_row.cpp framework/CheckRow.cpp framework/CheckRow.hpp)
