# SPDX-License-Identifier: MIT
# The sheet's zoom kept through the model's answers (mitcad#751) and its
# picture kept while the pointer moves (mitcad#759), hidden-edge dashes
# at every zoom (mitcad#2477), shaded faces in colour (mitcad#2660), shaded
# views kept as layers painted on workers (mitcad#4558): plain
# Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/drawing_sheet_view.cpp drawings/DrawingSheetView.cpp
                                drawings/DrawingSheetView.hpp)
