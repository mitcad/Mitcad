# SPDX-License-Identifier: MIT
# Where cli.bend_board (tools/cli/CMakeLists.txt) spends its time
# (mitcad#7177): it took over 100 s in the bundle checks and no log said
# which of its 170 bends, or which step of them. It runs with the model's
# times (MITCAD_LOG_TIMING: `Timing evaluate <feature>: <ms> ms`, `Timing
# script steps[<i>] <command>: <ms> ms, processor <ms> ms`, and of each Bend
# Board `Timing bend board <uid>: <n> hinges, <n> united: hinges ... ms,
# splits ... ms, sides ... ms, moves ... ms, wedges ... ms, union ... ms,
# rest ... ms`) and the unions' trace (MITCAD_UNION_TRACE: how many unions
# each bend's took, exact and fuzzy), so that every check's log of it says
# so. Neither changes a result.
if(TEST cli.bend_board)
  set_property(TEST cli.bend_board APPEND PROPERTY ENVIRONMENT "MITCAD_LOG_TIMING=1" "MITCAD_UNION_TRACE=1")
endif()
