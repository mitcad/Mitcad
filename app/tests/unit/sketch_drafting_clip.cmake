# SPDX-License-Identifier: MIT
# What the clipboard holds of sketch and drafting geometry (mitcad#4754):
# the latest copy of either kind wins, kept in the application where the
# clipboard cannot be written, and a sketch copy's drafting clip; plain Qt
# Gui on the offscreen platform.
target_sources(test_app PRIVATE tests/sketch_drafting_clip.cpp sketch/SketchClipboardData.cpp
               sketch/SketchClipboard.hpp)
