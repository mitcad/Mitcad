# SPDX-License-Identifier: MIT
# An optimized infill (mitcad#6068): a block's print strength study on the
# real kernel and mesher with one wall loop count, its zones of the uniform
# infill's mass, used in the body's print settings as Infill Zones, and
# written to a slicer's 3MF and read back
# (tests/simulation_infill_zones.json). Files go to the working directory.
if(BUILD_TESTING)
  set(mitcad_infill_zones_dir "${CMAKE_CURRENT_BINARY_DIR}/simulation-infill-zones")
  file(MAKE_DIRECTORY "${mitcad_infill_zones_dir}")
  add_test(NAME cli.simulation_infill_zones
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_infill_zones.json")
  set_tests_properties(cli.simulation_infill_zones PROPERTIES WORKING_DIRECTORY "${mitcad_infill_zones_dir}")
endif()
