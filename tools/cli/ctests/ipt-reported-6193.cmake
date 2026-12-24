# SPDX-License-Identifier: MIT
# Parts of the reported assembly of MitCad Cloud report #1634 whose holes and
# rectangular patterns deviated from the file's history (mitcad#6193, the
# follow-up of mitcad#6020), each found by its content id in cloud-1634/
# under MITCAD_MITCAD_REPORTED and imported alone with its design history and
# the app's hang limit (ipt-reported-items-test.py): the timeline items that
# deviated come in parametric, as decoded (skipped without the part).
# Each case: its label, the part, the items, and the items whose inputs must
# all be read (0: none asked).
#   symmetric_*: rectangular patterns with a symmetric direction (one of
#     500 copies, one symmetric in its second direction alone).
#   hole_plane_*: holes that start on a plane in which the part has no face
#     (tangent to a round part or through its axis), and the patterns and
#     mirrors of them.
#   hole_reversed_*: the same with the hole drilled along the plane's stored
#     normal; the sleeve's is copied by a circular pattern stored against
#     its axis (item 6).
#   hole_taper_*: holes with a taper pipe thread, whose bore is the thread's
#     cone down to its depth.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS
      "symmetric_two_directions;364071a2;11;0"
      "symmetric_along_y;a44eeeb5;22;0"
      "symmetric_wide;bd8bdee0;6;0"
      "symmetric_three;4b35589a;4;0"
      "symmetric_rack;abff50ab;4;0"
      "hole_reversed_ring;936c99bc;6;6"
      "hole_reversed_ring_twin;9234a455;6;0"
      "hole_reversed_shaft;8c68ce96;4;0"
      "hole_reversed_sleeve;0fbe488c;5,6;0"
      "hole_reversed_block;5393a697;6;0"
      "hole_plane_two_sides;935ebe8e;5,7;0"
      "hole_plane_top_a;500aa210;8;0"
      "hole_plane_top_b;6afca98e;8;0"
      "hole_plane_around_a;2fdc1dbe;6,7;0"
      "hole_plane_around_b;15992104;5,6;0"
      "hole_plane_around_c;92920404;6,7;0"
      "hole_plane_mirrored;da0b981a;5,6,8;0"
      "hole_plane_pin;d5fbd605;10;0"
      "hole_plane_through_a;a37b6cb0;12,13;0"
      "hole_plane_through_b;d454fee8;12,13;0"
      "hole_plane_through_c;3286490c;12,13;0"
      "hole_plane_slanted_a;7cd012ab;12,13;0"
      "hole_plane_slanted_b;3fa3a5a2;12,13;0"
      "hole_plane_flat;41b266b9;9;0"
      "hole_taper_eighth;394fab67;22,26;0"
      "hole_taper_quarter_a;6ea26810;22,26;0"
      "hole_taper_quarter_b;eda25f92;22,26;0"
      "hole_taper_four;55dd2e7f;34,38,43,45;0")
    list(GET case 0 label)
    list(GET case 1 part)
    list(GET case 2 items)
    list(GET case 3 read)
    set(read_items)
    if(NOT read STREQUAL "0")
      set(read_items --read ${read})
    endif()
    add_test(NAME cli.ipt_${label}_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/ipt-reported-items-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/ipt-reported-items-${label}"
              --part ${part} --items ${items} --label ${label} ${read_items})
    set_tests_properties(cli.ipt_${label}_reported PROPERTIES TIMEOUT 1800
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "ipt reported items ${label}: skipped")
  endforeach()
endif()
