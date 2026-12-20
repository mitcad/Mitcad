# SPDX-License-Identifier: MIT
# A sketch's region as a profile's section (mitcad#5762, GitHub #1807:
# Profile's Custom Sketch Profile) with the real kernel and no library: an
# angle of unequal legs placed 1000 mm long, a hollow section's hole open,
# the angle along two sketch lines, every member following the sketch, a
# member's Length edited, the cut list, a lost region in words. On a new
# design; all geometry synthetic.
add_test(NAME cli.build_sketch_section
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_sketch_section.json")
