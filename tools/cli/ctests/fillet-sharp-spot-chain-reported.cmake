# SPDX-License-Identifier: MIT
# A rounding of the chain where a slanted cylinder meets a loft on the
# reported designs of MitCad Cloud report #2038 (mitcad#5447), under
# MITCAD_MITCAD_REPORTED in cloud-2038/ (fillet-sharp-spot-chain-reported-test.py):
# at 1 and 3 mm it builds, or is refused in words without the geometry
# kernel's raw text, a narrow face named only where the rounding reaches
# past it at its place of the edge, that place painted (skipped without the
# designs; the synthetic case is geometry.narrow_reach_by_place).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_sharp_spot_chain_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-sharp-spot-chain-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-sharp-spot-chain-reported")
  set_tests_properties(cli.fillet_sharp_spot_chain_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet sharp spot chain reported: skipped")
endif()
