# SPDX-License-Identifier: MIT
# Print Regions (mitcad#3837) through the OCCT kernel: a box's STL mesh
# and a cone (a sloped solid) painted by height bands and angle growths,
# split into closed pieces, and the colors written to 3MF and OBJ files and
# read back as face appearances. Files go to the working directory.
set(mitcad_print_regions_dir "${CMAKE_CURRENT_BINARY_DIR}/print-regions")
file(MAKE_DIRECTORY "${mitcad_print_regions_dir}")
add_test(NAME cli.print_regions COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/print_regions.json")
set_tests_properties(cli.print_regions PROPERTIES WORKING_DIRECTORY "${mitcad_print_regions_dir}")
