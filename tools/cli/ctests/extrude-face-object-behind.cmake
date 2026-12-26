# SPDX-License-Identifier: MIT
# Extrude of a body face up to an object behind it, with the real kernel
# (mitcad#6987): it goes into the body up to the object, and past it by an
# offset longer than the way to it; the automatic operation is then Cut; To
# Next does not turn round.
add_test(NAME cli.extrude_face_object_behind
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/extrude_face_object_behind.json")
