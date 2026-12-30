# SPDX-License-Identifier: MIT
# More parts of the reported assembly of MitCad Cloud report #1634
# (mitcad#6209, the follow-up of mitcad#6194), as ipt-reported-6194.cmake
# has them: each found by its content id in cloud-1634/ under
# MITCAD_MITCAD_REPORTED, the timeline items named come in parametric
# (skipped without the part). One import per part.
#   sheet_flange: a sheet-metal flange beside a chamfered corner, whose wall
#     keeps the edge's width while the bend's end runs slanted from the
#     panel's corner (mitcad#6439), and the corner rounds and the cut after
#     it, which need its sheet.
#   stored_composite: a converted part's two tubes, which it only stores as
#     surfaces and a composite gathers.
#   gear: a generated gear's pitch cylinder (a surface through the whole
#     blank), its teeth (mitcad#6220: a gap's cut and its pattern, by the
#     gear's own numbers), and the set screw's hole drilled from the shaft's
#     axis with its pattern.
#   slot_end_*: a shaft's two flat notches whose ends are rounded over their
#     whole width from both corners: at the exact size, one round face each
#     (`matching`: the replay's bodies are the file's, face for face).
#   slot_beside_bevel: the two short edges where a narrow slot's sides meet
#     the bevel of a bore, rounded wider than they are long: the ball touches
#     the slot's side and the bevel only past the edges' ends (mitcad#6218).
#     The slot is cut before the bevel. (`kernel-trace`: a failure prints what
#     the geometry kernel raised.)
#   shaft_end_*: a shaft's end bevelled deeper than the flat in it: the
#     bevels of the rim's arcs on both sides of the flat are one cone across
#     it (mitcad#6219). The file names the longer arc and the circle at the
#     other end; the shorter arc comes from the history state.
# (Not here yet: b726c87d's items 19 and 20 mitcad#6217.)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS
      "sheet_flange;ea90c571;6,7,9,10"
      "stored_composite;c9a04a05;1"
      "gear;a072b6e0;4,6,12,13"
      "slot_end_1;0d391f78;3;--matching"
      "shaft_end_1;57c9006b;8;--matching"
      "slot_beside_bevel;5ebeeac8;7;--kernel-trace")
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
