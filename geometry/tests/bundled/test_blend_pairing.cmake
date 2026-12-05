# SPDX-License-Identifier: MIT
# Blend Surface's Reverse Edge Pairing: a lug turned a quarter turn to
# another bridged untwisted, a multi-edge chain paired the other way,
# closed chains unchanged (mitcad#3464).
target_sources(test_geometry_surfaces PRIVATE tests/test_blend_pairing.cpp)
add_test(NAME geometry.blend_pairing COMMAND test_geometry_surfaces blend_pairing)
