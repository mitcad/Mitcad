# SPDX-License-Identifier: MIT
# Drag the Timeline out by its edge (mitcad#6989, Preferences › Browser and
# Timeline): the preference (on without a saved choice, off saved and read
# back, the windows told once per change, Restore Defaults saving on, kept
# when the Timeline window's place is forgotten) and its settings transfer
# group. The preferences and the settings transfer come with
# tests/unit/browser_control_places.cmake.
target_sources(test_app PRIVATE tests/timeline_drag_out.cpp)
