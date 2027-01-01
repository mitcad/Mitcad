# SPDX-License-Identifier: MIT
# A Join never leaves its tool apart from a body it overlaps, nor out
# (mitcad#8094, GitHub mitcad/Mitcad#2141): the reporter's pipe half inside a
# cylinder, and a pipe across a thin twisted wall, joined by the Pipe and by
# Combine; the kernel's own union of the reported two. One ctest per part, the
# kernel's trace of each join printed.
target_sources(test_core_bridge PRIVATE tests/test_join_overlap.cpp)
foreach(part IN ITEMS reported wall guard apart stub kernel)
  add_test(NAME core.join_overlap.${part} COMMAND test_core_bridge join_overlap ${part})
  set_tests_properties(core.join_overlap.${part} PROPERTIES TIMEOUT 300
    ENVIRONMENT "MITCAD_BOOLEAN_TRACE=1;MITCAD_UNION_TRACE=1")
endforeach()

# (W-739) The kernel finds no crossing of two faces, at any fuzzy value.
add_test(NAME core.join_overlap.refused COMMAND test_core_bridge join_overlap refused)
set_tests_properties(core.join_overlap.refused PROPERTIES TIMEOUT 60
  ENVIRONMENT "MITCAD_BOOLEAN_TRACE=1;MITCAD_UNION_TRACE=1;MITCAD_TEST_OCCT_REFUSES=join sections")
