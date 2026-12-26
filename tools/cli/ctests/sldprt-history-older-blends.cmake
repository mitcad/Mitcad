# SPDX-License-Identifier: MIT
# The fillets, chamfer and shell of GitHub #1840's parts of 2006
# (mitcad#5923; sldprt-history-older-blends-test.py): the first part
# imported with its history replayed and kept, two fillets and a chamfer
# editable; each radius and the chamfer's distance and angle edited on its
# own in one opening, each edit undone before the next, and one edit saved
# and reopened. The sheet metal part (mitcad#6212) likewise, its sketched
# bend's angle edited. The shelled part the same way (mitcad#6107, port patch
# 6107): its 2 mm shell a feature, the wall and the fillet under it edited,
# the wall's edit the one saved and reopened. The shell's steps are traced
# (MITCAD_SHELL_TRACE), so that a failure shows which step failed. Skipped
# without the reporter's archive under MITCAD_MITCAD_REPORTED.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sldprt_history_older_blends
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-history-older-blends-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sldprt-history-older-blends")
  set_tests_properties(cli.sldprt_history_older_blends PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_IMPORT_TRACE=1;MITCAD_SHELL_TRACE=1"
    SKIP_REGULAR_EXPRESSION "sldprt history older blends: skipped"
    PASS_REGULAR_EXPRESSION "sldprt history older blends: ok")
endif()
