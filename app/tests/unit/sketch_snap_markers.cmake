# SPDX-License-Identifier: MIT
# The sketch snap markers (mitcad#4442): the marker per snap kind, its
# outline and its 1 px line at device ratio 1 and 2 (the snap's types from
# sketch/SketchSnap.hpp, its header only).
target_sources(test_app PRIVATE tests/sketch_snap_markers.cpp sketch/SnapMarkers.cpp sketch/SnapMarkers.hpp)
