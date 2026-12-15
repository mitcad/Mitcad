# SPDX-License-Identifier: MIT
# Offset Face and Press Pull (Continue: Offset) of a stepped bore's 36 mm
# land by 0.375 mm both ways, the bush revolved or its bore cut, with and
# without cosmetic M40x3 threads on the lands, Tangent Chain off and on
# (mitcad#4617). One ctest per part. With the offset's traces on
# (MITCAD_IMPORT_TRACE: each moved face, its edges and the faces beyond
# them, each way tried; MITCAD_SHELL_TRACE: each way's own failure), so
# that a failing part's log shows where the offset failed.
target_sources(test_core_bridge PRIVATE tests/test_stepped_bore_offset.cpp)
foreach(made IN ITEMS revolved cut)
  foreach(threads IN ITEMS plain threaded)
    foreach(chain IN ITEMS alone chain)
      add_test(NAME core.stepped_bore_offset.${made}_${threads}_${chain}
               COMMAND test_core_bridge stepped_bore_offset ${made}_${threads}_${chain})
      set_tests_properties(core.stepped_bore_offset.${made}_${threads}_${chain} PROPERTIES
                           TIMEOUT 300 ENVIRONMENT "MITCAD_IMPORT_TRACE=1;MITCAD_SHELL_TRACE=1")
    endforeach()
  endforeach()
endforeach()
