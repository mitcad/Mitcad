# SPDX-License-Identifier: MIT
# The constraints of 2D drafting on the canvas (mitcad#4753): the marks read
# from drafting_view's answer, laid out at a fixed size on the screen, picked
# by the pointer and logged. Plain Qt.
target_sources(test_app PRIVATE tests/draft_constraint_marks.cpp drawings/DraftConstraintMarks.cpp
               drawings/DraftConstraintMarks.hpp sketch/ConstraintSymbolStrokes.hpp)
