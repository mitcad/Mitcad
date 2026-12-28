# SPDX-License-Identifier: MIT
# Offset of faces across seams on a reported plate's own stored body
# (mitcad#4913), on a case of MITCAD_GEOMETRY_CASES written by the import's
# dump: the rib's walls, their bevels and the roundings beside them moved by
# -0.1 without the tangent chain lose the body the cells. Run by
# cli.offset_across_seams_rib_state, which makes the case.
target_sources(test_geometry_booleans PRIVATE tests/test_offset_face_across_seams_state_case.cpp)
