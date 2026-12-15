# SPDX-License-Identifier: MIT
# Several picks as one path (mitcad#4568, MitCad Cloud feedback report 1802):
# the reported spring's Path (a sketch arc, a Blend Curve and a Helix Curve)
# refused with the same Composite Curve step in either pick order; curve
# features, two sketches' curves and two bodies' edges in an input that takes
# curve features; one source passing; a sketch-only input's own instruction.
# Plain Qt Core (framework/Selection.cpp is in test_app already).
target_sources(test_app PRIVATE tests/path_sources.cpp commands/PathSources.cpp commands/PathSources.hpp)
