# SPDX-License-Identifier: MIT
# A part of f3d.corpus_designs out of its time ends itself before its ctest
# TIMEOUT, names its design as still running with its check time, and
# leaves no import running (mitcad#5073; f3d-design-part-deadline-test.cmake,
# mitcad_run_parallel --deadline). Needs no corpus; POSIX only (a shell
# script stands in for mitcad-cli).
if(TARGET mitcad_run_parallel AND NOT WIN32)
  add_test(NAME cli.f3d_design_part_deadline
    COMMAND "${CMAKE_COMMAND}" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-design-part-deadline"
            "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-design-part-deadline-test.cmake")
  set_tests_properties(cli.f3d_design_part_deadline PROPERTIES TIMEOUT 120)
endif()
