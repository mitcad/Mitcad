# SPDX-License-Identifier: MIT
# A probe, not registered as a test (mitcad#3796, GitHub #1319): a hinge
# barrel's end rim rounded with 0.8 beside the leaf, its notch and small
# roundings: the rim's tangent chain, MitCad's fillet and OCCT's own, the
# vertices whose tolerances are inflated, printed.
target_sources(test_geometry_fillet_f_n PRIVATE tests/probe_fillet_hinge_rim.cpp)
