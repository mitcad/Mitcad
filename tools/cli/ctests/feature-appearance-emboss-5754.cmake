# SPDX-License-Identifier: MIT
# An appearance that follows an Emboss's faces with the real kernel
# (mitcad#5754, GitHub mitcad/Mitcad#1794): Emboss1 of two rectangles on a
# plate given red once; a third profile added and an original one taken
# away, the faces it makes now are red and the plate's own are not; a
# face's own appearance first; suppressed, restored, deleted and undone,
# Default and undo.
add_test(NAME cli.feature_appearance_emboss
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/feature_appearance_emboss.json")
