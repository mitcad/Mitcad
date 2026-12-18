# SPDX-License-Identifier: MIT
# Offset Face of a flat face past pads near its edge, where the face beside
# it narrows that way, and the Shell after it (mitcad#5336): the eleven
# stress items of mitcad#4427 through mitcad-cli, each with the steps the
# stress run gives it (primitives, the turned pad as a box turned by a Move
# and joined by a Combine, holes as a cut and a Rectangular Pattern, the
# final turns and the move far out), the moved face named instead of picked
# by a point. Each script requires one valid body and its volume: the body
# the item asks for, built beside it at the end and compared, less the holes
# or the shell's hollow. The geometry tests offset_face_pad_past_narrowing_edge
# and shell_after_offset_face_past_edge build the same shapes directly; these
# run them as the stress run does, through the model. With
# MITCAD_SHELL_TRACE, a failing one's output names the first failing face.
foreach(script
    offset_face_long_frustum_turned_pad
    offset_face_small_frustum_turned_pad_placed
    offset_face_half_ring_turned_pad
    offset_face_frustum_two_pads_holes
    offset_face_large_frustum_two_pads_holes
    offset_face_large_frustum_two_pads
    offset_face_small_frustum_holes_two_pads
    shell_after_offset_face_ball_turned_pad
    shell_after_offset_face_small_ball_turned_pad_far
    shell_after_offset_face_ball_two_pads
    shell_after_offset_face_frustum_turned_pad_far)
  add_test(NAME cli.${script} COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json")
  set_tests_properties(cli.${script} PROPERTIES ENVIRONMENT "MITCAD_SHELL_TRACE=1")
endforeach()
