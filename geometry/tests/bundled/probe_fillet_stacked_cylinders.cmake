# SPDX-License-Identifier: MIT
# A probe, not registered as a test (mitcad#4108, GitHub #1426): the concave
# arc between two stacked offset round extrusions rounded and chamfered at
# many sizes, each step of MitCad's dressup on its own (its result, the
# kernel's own dressup, the narrow-face words, the narrow face continued,
# the wall route of ended_on_end_planes), printed.
target_sources(test_geometry_fillet_o_s PRIVATE tests/probe_fillet_stacked_cylinders.cpp)
