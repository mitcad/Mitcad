# SPDX-License-Identifier: MIT
# Fillets of 2 mm with a tangent chain on the reported design of MitCad
# Cloud report #2276 (mitcad#5921), under MITCAD_MITCAD_REPORTED in
# cloud-2276/ (fillet-undefined-normal-chain-reported-test.py): the
# reporter's first session in two openings: the hover's tangent chains
# answered and the pick previewed, then its fillet added; no step reports
# the error of the face with no normal at an edge's end, the pick is rounded
# at 2 mm past the point where an earlier rounding takes the edge's place
# (mitcad#6050), with its volume and faces (skipped without the design; the
# synthetic cases are geometry.dressup_chain_undefined_normal and
# geometry.fillet_ending_in_rounding). The fillets are traced, which changes
# no result: the log then says why a way round the kernel's failure was
# refused.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_undefined_normal_chain_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-undefined-normal-chain-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-undefined-normal-chain-reported")
  set_tests_properties(cli.fillet_undefined_normal_chain_reported PROPERTIES TIMEOUT 2400
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_DRESSUP_TRACE=1"
    SKIP_REGULAR_EXPRESSION "fillet undefined normal chain reported: skipped")
endif()
