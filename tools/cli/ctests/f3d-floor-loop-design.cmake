# SPDX-License-Identifier: MIT
# The floor-loop design's two versions, each imported once and checked by
# the three tests that imported it on their own (mitcad#5992;
# f3d-floor-loop-design-test.cmake), the design found by its content id in
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS. Its parts:
# f3d-floor-loop-roundings-test.cmake (mitcad#4960, mitcad#5057: Mirror3
# verified, the replay first deviating at Fillet34, which falls back,
# Fillet44 verified, Extrude16 and Extrude54 read, the seven skipped items),
# f3d-mirror-features-order-test.cmake (mitcad#4910, mitcad#4978,
# mitcad#5027: Mirror3 from the features' mirror without a retry and
# without the file's bodies brought in, Extrude43's profiles as decoded)
# and f3d-relationship-sides-read-test.cmake (mitcad#4985: the two
# relationship items parametric with their inputs read). One test per
# version; skipped without its version. They replay only the items the parts
# read, as a whole import takes four to five minutes; the whole imports,
# with every check of the parts (the summary, the first deviation, Fillet44),
# are cli.f3d_floor_loop_design_whole.<content id>, which run in the checks
# twice a day (tools/test-categories.tsv).
foreach(floor_loop_design IN ITEMS de7b8b9d a9e82a9a)
  add_test(NAME cli.f3d_floor_loop_design.${floor_loop_design}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${floor_loop_design}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-floor-loop-design"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-floor-loop-design-test.cmake")
  set_tests_properties(cli.f3d_floor_loop_design.${floor_loop_design} PROPERTIES TIMEOUT 900
    SKIP_REGULAR_EXPRESSION "f3d floor loop design: skipped")
  add_test(NAME cli.f3d_floor_loop_design_whole.${floor_loop_design}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${floor_loop_design}" -DWHOLE=ON
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-floor-loop-design"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-floor-loop-design-test.cmake")
  set_tests_properties(cli.f3d_floor_loop_design_whole.${floor_loop_design} PROPERTIES TIMEOUT 1800
    SKIP_REGULAR_EXPRESSION "f3d floor loop design, whole: skipped")
endforeach()
