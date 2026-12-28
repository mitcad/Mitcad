# SPDX-License-Identifier: MIT
# The keys a field open over the Model tab's drawing area leaves
# (mitcad#6765): the in-place text editor and a constraint's expression keep
# the keyboard. DraftingCanvas.cpp comes with tests/unit/drafting_tiles.cmake.
target_sources(test_app PRIVATE tests/draft_field_keys.cpp drawings/DraftTextEditor.cpp drawings/DraftTextEditor.hpp
               drawings/DraftTextToolbar.cpp drawings/DraftTextToolbar.hpp)
