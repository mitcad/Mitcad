# SPDX-License-Identifier: MIT
# A probe, not registered as a test (mitcad#3903): a planar body face's
# profile offset step by step (the face's location, the offset's edges and
# their 2D curves, the face made from them, its prism, with BRepCheck's
# findings) for a disc's top and a plate's top with a round hole beside a
# block's top, and extrude_face with the offsets.
target_sources(test_geometry_base PRIVATE tests/probe_face_profile_offset.cpp)
