# SPDX-License-Identifier: MIT
# mitcad-cli convert of a design's drawing to DXF in each version from r2000
# to r2018 and read back, the notes of what R2000 has no form for, a version
# not written refused (mitcad#5131, drafting-dxf-version-test.cmake).
add_test(NAME cli.drafting_dxf_version
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drafting-dxf-version"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drafting-dxf-version-test.cmake")
