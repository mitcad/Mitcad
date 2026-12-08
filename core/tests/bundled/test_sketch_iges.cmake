# SPDX-License-Identifier: MIT
# A whole-body section sketch written to DXF and IGES with the real kernel
# (mitcad#3540): a block with a hole through it cut by a plane parallel to
# its base and by one tilted 30 degrees, a whole-body Intersect, and
# export_sketch to .dxf and .igs; the IGES file read back by OCCT's reader
# as free curves at z = 0 in sketch coordinates, with the section's
# lengths and box and the unit asked for; the body and the sketch left as
# they were, an edit before the export in its file. One ctest per part;
# the files go to the build directory.
target_sources(test_core_bridge PRIVATE tests/test_sketch_iges.cpp)
target_link_libraries(test_core_bridge PRIVATE TKXSBase TKDEIGES)
foreach(part IN ITEMS section oblique)
  add_test(NAME core.sketch_iges.${part}
           COMMAND test_core_bridge sketch_iges ${part} "${CMAKE_CURRENT_BINARY_DIR}/sketch-iges-files/${part}")
  set_tests_properties(core.sketch_iges.${part} PROPERTIES TIMEOUT 300)
endforeach()
