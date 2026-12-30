# SPDX-License-Identifier: MIT
# The Wing Structure panel's edge stock, skins, lightening openings, joints
# and control surfaces (mitcad#7785): their definition made and loaded back,
# the rows' actions, body numbers, marks and refusals. The panel's sources are
# in wing_structure_inputs.cmake.
target_sources(test_app PRIVATE tests/wing_structure_parts.cpp)
