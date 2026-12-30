# SPDX-License-Identifier: MIT
# A fillet weld round a round branch standing on a round pipe (mitcad#5720),
# with the real kernel:
# - cli.weld_pipe_branch: found all round the seam, previewed and added, its
#   sections laid on both curved faces and lofted, one valid bead whose legs
#   lie on the pipes' own faces, the seam's length and the bead's volume;
#   cosmetic, and refused in words where the main pipe ends 1 mm beyond the
#   seam, under the toe; last the bead and both pipes joined (mitcad#7449).
# - cli.weld_pipe_branch_and_branch, cli.weld_pipe_branch_and_main: the bead
#   and one of the pipes, each cut by the other and joined (mitcad#7449).
#   Scripts of their own, as a script ends at its first failure.
# - cli.weld_pipe_branch_slanted: a branch at 30 degrees, whose long thin bead
#   the interference check took for inside out; it only touches both pipes,
#   and is joined with them (mitcad#7449).
# Their outputs tell which operation a failure is of and where: a line per
# boolean (MITCAD_BOOLEAN_TRACE), the unions with the kernel's warnings and
# the faces its checker refuses (MITCAD_UNION_TRACE). A union that fails
# leaves its shapes in weld-pipe-branch-unions/ (MITCAD_UNION_DUMP), to be
# run again in DRAW.
set(weld_pipe_branch_unions "${CMAKE_CURRENT_BINARY_DIR}/weld-pipe-branch-unions")
file(MAKE_DIRECTORY "${weld_pipe_branch_unions}")
foreach(script weld_pipe_branch weld_pipe_branch_and_branch weld_pipe_branch_and_main weld_pipe_branch_slanted)
  add_test(NAME cli.${script}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json")
  set_tests_properties(cli.${script} PROPERTIES TIMEOUT 300
    ENVIRONMENT "MITCAD_BOOLEAN_TRACE=1;MITCAD_UNION_TRACE=1;MITCAD_UNION_DUMP=${weld_pipe_branch_unions}")
endforeach()
