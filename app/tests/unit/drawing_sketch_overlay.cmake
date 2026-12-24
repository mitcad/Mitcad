# SPDX-License-Identifier: MIT
# The editing overlays of an open drawing sketch (mitcad#5832): the
# drawing_sketch answer read, its handles laid out on the sheet, picked by
# the pointer and logged, its dimension values found. Plain Qt.
target_sources(test_app PRIVATE tests/drawing_sketch_overlay.cpp drawings/DrawingSketchOverlay.cpp
               drawings/DrawingSketchOverlay.hpp drawings/DraftConstraintMarks.cpp
               drawings/DraftConstraintMarks.hpp sketch/ConstraintSymbolStrokes.hpp)
