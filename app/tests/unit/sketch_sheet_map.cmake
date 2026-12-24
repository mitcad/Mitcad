# SPDX-License-Identifier: MIT
# A drawing sketch's plane on the sheet (mitcad#5845): the view's map read,
# sketch points placed on the sheet at any scale and turn and back. Plain Qt.
target_sources(test_app PRIVATE tests/sketch_sheet_map.cpp drawings/SketchSheetMap.cpp drawings/SketchSheetMap.hpp)
