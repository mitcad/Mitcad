# SPDX-License-Identifier: MIT
# The rounding of a valley between two tubes that runs on down the crease of
# their foot roundings to the plate, coming in parametric (mitcad#5884;
# f3d-tube-valley-end-rounding-test.cmake), the design found by its content
# id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS, imported up to the item;
# while it fails it prints the foot roundings' face join, what lies round
# the failed corner and the rounding's tries, keeps the kernel's inputs for
# the OCCT lab in its work folder and imports the design once more with the
# join of pieces over other ranges of u left out, for the comparison;
# also the suppressed rounding of three tubes' rims on a plane before it,
# built without a failed kernel build (mitcad#6082); skipped without the
# design.
add_test(NAME cli.f3d_tube_valley_end_rounding
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-tube-valley-end-rounding"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-tube-valley-end-rounding-test.cmake")
set_tests_properties(cli.f3d_tube_valley_end_rounding PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d tube valley end rounding: skipped")
