# SPDX-License-Identifier: MIT
# 2D drafting snaps on a drawing's sheet (mitcad#4738): the model's
# drafting_snap answer read, each snap's marker and hint, the drafting
# snaps' own markers (sketch/SnapMarkers.cpp, in test_app through
# sketch_snap_markers.cmake) and the snapper's moves and presses against a
# stand-in of the query.
target_sources(test_app PRIVATE tests/draft_snap.cpp drawings/DraftSnap.cpp drawings/DraftSnap.hpp)
