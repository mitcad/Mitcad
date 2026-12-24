# SPDX-License-Identifier: MIT
# A rounding of the chain where a slanted cylinder meets a loft on the
# reported designs of MitCad Cloud report #2038 (mitcad#5447, mitcad#5595),
# under MITCAD_MITCAD_REPORTED in cloud-2038/
# (fillet-sharp-spot-chain-reported-test.py): at 1 and 3 mm on the first
# design it is built, the body a valid solid of the expected volume and
# faces (the rounding vanishes at vertices where the sphere and the loft
# go on tangent, port patch 5595), on the simplified design too; otherwise
# built, or refused in words without the geometry
# kernel's raw text, a narrow face named only where the rounding reaches
# past it at its place of the edge, that place painted; on the simplified
# design also the curve where its two cylinders meet at 1 and 3 mm (skipped
# without the designs; the synthetic case of mitcad#5447 is
# geometry.narrow_reach_by_place). On the cleaned design it is built at both
# radii, a valid solid of the expected volume and faces, its pieces of the
# loft's end narrower than 0.01 mm sewn into edges (mitcad#5695). One test
# per design (mitcad#6363): the three one after the other took 167 and 188 s
# in the two checks with port patch 5595.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(sharp_spot_design IN ITEMS first cleaned simplified)
    add_test(NAME cli.fillet_sharp_spot_chain_reported.${sharp_spot_design}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-sharp-spot-chain-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --design "${sharp_spot_design}"
              --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-sharp-spot-chain-reported")
    set_tests_properties(cli.fillet_sharp_spot_chain_reported.${sharp_spot_design} PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "fillet sharp spot chain reported: skipped")
  endforeach()
endif()
