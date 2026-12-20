# SPDX-License-Identifier: MIT
# Tube (mitcad#5761) with the real kernel: a tube's volume pi (R^2 - r^2) h,
# its faces (the outside side0, the bore side1), a parameter of its inner
# diameter followed, an inner diameter not below the outer one refused in
# words, a negative and a symmetric height, a tube cut from, joined to and
# intersected with a box, placed by at on an axis and on a plane, and a
# fillet on the bore's edge kept through a new inner diameter
# (tests/primitive_tube.json).
add_test(NAME cli.primitive_tube
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/primitive_tube.json")
