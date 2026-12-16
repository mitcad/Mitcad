# SPDX-License-Identifier: MIT
# Envelope's Box shape (mitcad#5019) through the OCCT kernel: an L bracket
# turned 30 degrees boxed square to the component's axes touches its
# extremes grown by the offset (the tight box of its faces), boxed square
# to its own frame is its 100 x 40 x 60 box, rounding grows the sizes to
# multiples evenly and a per-side offset keeps the bottom on the bracket's;
# every box follows the bracket made longer; a detail size with the Box
# shape is refused.
add_test(NAME cli.envelope_box COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/envelope-box.json")
