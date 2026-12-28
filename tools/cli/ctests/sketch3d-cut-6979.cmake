# SPDX-License-Identifier: MIT
# Trim, Extend, Break and Offset of 3D sketch curves (mitcad#6979) with the
# real kernel (tests/sketch3d_cut_6979.json): a spline trimmed at a line's
# crossing keeps its id and the Loft through it rebuilds; two rails extended
# to a construction plane follow it, and the Boundary Surface between them
# too; a rail split in two still carries the Boundary Surface and a Pipe; a
# chain in no one plane is refused by Offset. A few small bodies, seconds.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_cut_6979
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch3d_cut_6979.json")
  set_tests_properties(cli.sketch3d_cut_6979 PROPERTIES TIMEOUT 120)
  if(WIN32)
    set_property(TEST cli.sketch3d_cut_6979 APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
