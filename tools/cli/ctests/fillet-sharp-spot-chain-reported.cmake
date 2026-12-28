# SPDX-License-Identifier: MIT
# A rounding of the chain where a slanted cylinder meets a loft on the
# cleaned design of MitCad Cloud report #2038 (mitcad#5447, mitcad#5695),
# under MITCAD_MITCAD_REPORTED in cloud-2038/
# (fillet-sharp-spot-chain-reported-test.py): built at 1 and 3 mm, a valid
# solid of the expected volume and faces, its pieces of the loft's end
# narrower than 0.01 mm sewn into edges (skipped without the design). The
# script's other two designs are not tests: their rounding is the case of
# port patch 5595.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_sharp_spot_chain_reported.cleaned
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-sharp-spot-chain-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --design "cleaned"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-sharp-spot-chain-reported")
  set_tests_properties(cli.fillet_sharp_spot_chain_reported.cleaned PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet sharp spot chain reported: skipped")
endif()
