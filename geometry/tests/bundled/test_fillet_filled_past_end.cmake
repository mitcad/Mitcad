# SPDX-License-Identifier: MIT
# A channel's floor and outer wall rounded with 9, the channel ending at a
# wall 1 thick whose slot reaches the floor, a gap and a block beyond: the
# rounding's fill runs on through the slot and across the gap and is merged
# with the body, the volume exact against the fill made apart; a rib-side
# rounding whose rib ends at the end wall keeps the kernel's end
# (mitcad#5061).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_filled_past_end.cpp)
add_test(NAME geometry.fillet_filled_past_end COMMAND test_geometry_fillet_f_n fillet_filled_past_end)
set_tests_properties(geometry.fillet_filled_past_end PROPERTIES TIMEOUT 300)
