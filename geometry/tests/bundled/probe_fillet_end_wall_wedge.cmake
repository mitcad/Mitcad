# SPDX-License-Identifier: MIT
# A probe, not registered as a test (mitcad#2545, GitHub #722): a block's
# front top edge rounded up to where a second block joined beside it
# begins, the second block's front and top flush, forward, back, higher or
# lower: MitCad's fillet and OCCT's own, the faces left in the plane where
# the rounding ends, printed.
target_sources(test_geometry_fillet_a_e PRIVATE tests/probe_fillet_end_wall_wedge.cpp)
