# SPDX-License-Identifier: MIT
# MitCad Cloud report #2198's design (mitcad#5720), the archive under
# MITCAD_MITCAD_REPORTED in cloud-2198/: a 3 mm fillet weld round a pipe
# branch meeting the main pipe at 30 degrees, refused before because a toe a
# leg along a tangent lies off the round pipe, picked on the outer seam's two
# edges as reported, its bead one valid solid touching both pipes, and kept
# when the design is saved and opened again (weld-branch-reported-test.cmake;
# skipped without the design; the synthetic case is cli.weld_pipe_branch).
# cli.weld_branch_reported_kinds, twice a day (tools/test-categories.tsv,
# mitcad#6052: every kind in one test took over 100 s): the weld found on the
# outer seam (not the bore), picked edge by edge, cosmetic and rebuilt.
foreach(mitcad_weld_kinds OFF ON)
  set(mitcad_weld_name weld_branch_reported)
  set(mitcad_weld_folder weld-branch-reported)
  if(mitcad_weld_kinds)
    set(mitcad_weld_name weld_branch_reported_kinds)
    set(mitcad_weld_folder weld-branch-reported-kinds)
  endif()
  add_test(NAME cli.${mitcad_weld_name}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/${mitcad_weld_folder}" "-DKINDS=${mitcad_weld_kinds}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/weld-branch-reported-test.cmake")
  set_tests_properties(cli.${mitcad_weld_name} PROPERTIES
    SKIP_REGULAR_EXPRESSION "weld branch reported: skipped" TIMEOUT 600)
  if(WIN32)
    set_property(TEST cli.${mitcad_weld_name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endforeach()
