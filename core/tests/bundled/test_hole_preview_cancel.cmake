# SPDX-License-Identifier: MIT
# A Hole's preview given up on a cancel while its kernel call does not return
# (mitcad#8156), in the hole's tool and in working out the removed material;
# the next preview and the hole itself compute, and nothing else changes.
target_sources(test_core_bridge PRIVATE tests/test_hole_preview_cancel.cpp)
add_test(NAME core.hole_preview_cancel COMMAND test_core_bridge hole_preview_cancel)
set_tests_properties(core.hole_preview_cancel PROPERTIES TIMEOUT 120)
