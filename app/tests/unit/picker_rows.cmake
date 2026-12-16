# SPDX-License-Identifier: MIT
# The project picker's rows in Design mode (mitcad#5090): several designs
# chosen with Ctrl+click and Shift+click, the project and folder rows not
# selectable, the files in the list's order; one design in the single mode.
# Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/picker_rows.cpp projects/PickerRows.cpp projects/PickerRows.hpp)
