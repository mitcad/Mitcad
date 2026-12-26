# SPDX-License-Identifier: MIT
# Parts of the reported assembly of MitCad Cloud report #1634 whose replay
# deviated in the whole assembly's import (mitcad#6194, the follow-up of
# mitcad#6020), each found by its content id in cloud-1634/ under
# MITCAD_MITCAD_REPORTED and imported alone with its design history and the
# app's hang limit (ipt-reported-items-test.py): the timeline items named
# come in parametric (skipped without the part). One import per part.
#   move_*: a direct edit's face moves, which the decoder dropped without a
#     word (the last items of three parts).
#   region_*: cuts whose selected boundary the replay found no regions for:
#     among many equal areas, for two selections that overlap, along a side
#     that a construction line closes, and in a sketch with texts thousands
#     of kilometres away.
#   closed_*: revolutions of a profile whose sides on the axis the sketch
#     leaves open and the file closed; then a ball joined into a bearing's
#     grooves, which it only touches, and its pattern (mitcad#6209).
#   axis_profile: a revolution of five profiles, one a union of regions.
#   tube_shell: a shell open at both ends, its faces found by their names.
#   tooth_*: a pattern of two cuts, one of them suppressed in the file; then
#     a hole drilled from the shaft's axis out through its wall, and its
#     pattern (mitcad#6209).
#   edges_*: fillets whose edges the history alone does not tell, found by
#     their names (two and four edges among twelve the rounding changed);
#     then, in the pocket's part, two edges of 1 mm beside earlier roundings
#     of the same radius, which the new ones take away, and their pattern
#     (mitcad#6217).
#   threads_language: a turned part saved in another language, its two
#     threads known by their class, not by their name, and the end of its
#     keyway rounded over its whole width (mitcad#6209; `matching`).
#   ring_face: a disc joined to a body beside it, its side one face, which
#     the replay had left in two sectors (mitcad#6209; `matching`: the
#     replay's bodies are the file's, face for face).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS
      "move_4_faces;1ddbb3f7;17"
      "move_18_faces;ac372233;172"
      "move_twice;3a32f544;80,81"
      "region_equal_areas_1;9621f35a;6"
      "region_equal_areas_2;1e23bc7e;6"
      "region_equal_areas_3;b880e117;6"
      "region_equal_areas_4;d83461c4;3"
      "region_overlapping;d5fcde01;4"
      "region_closing_line;5c7159e1;160"
      "region_far_texts;2318d6cc;1"
      "closed_profile_1;4c2dbc37;1,3,4"
      "closed_profile_2;53d42bf5;1,3,4"
      "axis_profile;9fe59e4f;17"
      "tube_shell;49dba9a5;2"
      "tooth_pattern_1;4c458197;8,20,21"
      "tooth_pattern_2;e55b9266;8,19,20"
      "edges_two_of_twelve;ebdd920b;13"
      "edges_four_of_twelve;c4aeb2e9;12"
      "edges_pocket;b726c87d;17,19,20"
      "threads_language;f32bef15;2,3,6;--matching"
      "ring_face;2328c6ec;5;--matching")
    list(GET case 0 label)
    list(GET case 1 part)
    list(GET case 2 items)
    list(LENGTH case parts)
    set(options)
    if(parts GREATER 3)
      list(GET case 3 options)
    endif()
    add_test(NAME cli.ipt_${label}_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/ipt-reported-items-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/ipt-reported-items-${label}"
              --part ${part} --items ${items} --label ${label} ${options})
    set_tests_properties(cli.ipt_${label}_reported PROPERTIES TIMEOUT 1800
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "ipt reported items ${label}: skipped")
  endforeach()
endif()
