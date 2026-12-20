# SPDX-License-Identifier: MIT
# The 2D drafting snap toggles (owner's decisions of 14.12.2026): F3, F8,
# F10 and F11 and the four status buttons, what each asks for.
target_sources(test_app PRIVATE tests/draft_snap_toggles.cpp drawings/DraftSnapToggles.cpp drawings/DraftSnapToggles.hpp)
