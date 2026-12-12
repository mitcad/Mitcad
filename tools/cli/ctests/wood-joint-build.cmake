# SPDX-License-Identifier: MIT
# Wood joints between members the Build tab places (mitcad#4323): a rail's
# end face against a post's side, both Build-placed timber in components of
# their own, the rail by two points with a frame of its own and, in the
# second test, held by a joint on the post's mount. Pocket Hole at the
# panel's defaults and at the values of the report, a dado and a mortise
# and tenon preview; the rail's far end face is refused in words. On the
# synthetic timber of build_panels.mitcad.
add_test(NAME cli.wood_joint_build
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wood_joint_build.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panels.mitcad")
add_test(NAME cli.wood_joint_build_joined
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wood_joint_build_joined.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panels.mitcad")
