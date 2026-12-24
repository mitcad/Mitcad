# SPDX-License-Identifier: MIT
# MitCad Cloud report #2287's design (mitcad#5928), the archive under
# MITCAD_MITCAD_REPORTED in cloud-2287/: Loft between the split faces of a
# rectangular tube whose upper half is turned about the edge the faces share,
# with Keep Opening: free and Tangent ends, either order, the turn changed,
# one valid hollow solid each time; off, filled as before; kept when the
# design is saved and opened again; the walls tangent to Body2's along the
# Tangent end and the section through the bend one face with one hole
# (mitcad#6051) (loft-keep-opening-reported-test.cmake;
# skipped without the design; the synthetic case is
# geometry.loft_keep_opening).
add_test(NAME cli.loft_keep_opening_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/loft-keep-opening-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/loft-keep-opening-reported-test.cmake")
set_tests_properties(cli.loft_keep_opening_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "loft keep opening reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.loft_keep_opening_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
