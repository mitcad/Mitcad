# SPDX-License-Identifier: MIT
# A rounding of the chain where a slanted cylinder meets a loft on the
# cleaned design of MitCad Cloud report #2038 (mitcad#5447, mitcad#5695),
# under MITCAD_MITCAD_REPORTED in cloud-2038/
# (fillet-sharp-spot-chain-reported-test.py): built at 1 and 3 mm, a valid
# solid of the expected volume and faces, its pieces of the loft's end
# narrower than 0.01 mm sewn into edges (skipped without the design). The
# script's first design is not a test: its rounding is the case of port
# patch 5595.
# On the simplified design (cli.fillet_sharp_spot_chain_reported.simplified,
# mitcad#5696) the curve where its two cylinders meet is built at 1 and 3 mm
# too, with the volume it adds: the rounding vanishes along the end
# cylinder's rim, which the other passes within its tolerance once the end's
# narrow pieces are sewn (port patch 5696; geometry.port.5696 has a
# synthetic body of that case).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_sharp_spot_chain_reported.cleaned
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-sharp-spot-chain-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --design "cleaned"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-sharp-spot-chain-reported")
  set_tests_properties(cli.fillet_sharp_spot_chain_reported.cleaned PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet sharp spot chain reported: skipped")
  add_test(NAME cli.fillet_sharp_spot_chain_reported.simplified
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-sharp-spot-chain-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --design "simplified"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-sharp-spot-chain-reported")
  set_tests_properties(cli.fillet_sharp_spot_chain_reported.simplified PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet sharp spot chain reported: skipped")
endif()
