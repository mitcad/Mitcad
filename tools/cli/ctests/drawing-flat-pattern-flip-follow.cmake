# SPDX-License-Identifier: MIT
# A Flat Pattern view turned to its other side through OCCT (mitcad#4781):
# a dimension, a note and a diameter on the developed blank's edges keep
# their picks and values when the view is flipped, flipped back and when
# the body's Seen From changes; the note's and the diameter's texts and a
# detail circle are mirrored onto the same features; undo and redo take
# them along.
add_test(NAME cli.drawing_flat_pattern_flip_follow
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_flat_pattern_flip_follow.json")
set_tests_properties(cli.drawing_flat_pattern_flip_follow PROPERTIES TIMEOUT 300)
