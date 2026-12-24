# SPDX-License-Identifier: MIT
# Fillets of 2 mm with a tangent chain on the reported design of MitCad
# Cloud report #2276 (mitcad#5921), under MITCAD_MITCAD_REPORTED in
# cloud-2276/ (fillet-undefined-normal-chain-reported-test.py): the
# reporter's single pick, six-edge set and the five edges beside the pick,
# beside a face with no normal at an edge's end; the hover's tangent chains
# are answered, no step reports the normal's error, the pick and the six
# edges are rounded at 2 mm past the point where an earlier rounding takes
# the edge's place (mitcad#6050), the five edges are rounded or named, the
# preview, the fillet and the saved design opened again agree (skipped
# without the design; the synthetic cases are
# geometry.dressup_chain_undefined_normal and
# geometry.fillet_ending_in_rounding). Each of the ten runs computes the
# design's fillets. The fillets are traced, which changes no result: the log
# then says why a way round the kernel's failure was refused.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_undefined_normal_chain_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-undefined-normal-chain-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-undefined-normal-chain-reported-session"
            --part session)
  set_tests_properties(cli.fillet_undefined_normal_chain_reported PROPERTIES TIMEOUT 2400
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_DRESSUP_TRACE=1"
    SKIP_REGULAR_EXPRESSION "fillet undefined normal chain reported: skipped")
  # (mitcad#6054) The test above is the reporter's first session in two
  # openings of the design: the hover and the pick's preview, and the pick's
  # fillet added, with its volume and faces (mitcad#6050). All of the runs
  # described at the top are this one, some 500 s, twice a day
  # (tools/test-categories.tsv).
  add_test(NAME cli.fillet_undefined_normal_chain_reported_whole
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-undefined-normal-chain-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-undefined-normal-chain-reported"
            --part whole)
  set_tests_properties(cli.fillet_undefined_normal_chain_reported_whole PROPERTIES TIMEOUT 2400
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_DRESSUP_TRACE=1"
    SKIP_REGULAR_EXPRESSION "fillet undefined normal chain reported: skipped")
endif()
