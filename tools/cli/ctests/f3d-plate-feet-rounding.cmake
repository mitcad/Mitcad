# SPDX-License-Identifier: MIT
# A plate's underside rounded along the conical feet of bosses and a
# bracket's side rounded along a bevel (mitcad#4481;
# f3d-plate-feet-rounding-test.cmake), the design and its earlier copy found
# by their content ids in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Fillet3,
# Fillet1 and OffsetFaces1 (mitcad#5411, mitcad#7740) parametric and
# verified without a retry, the suppressed Thread1 with its definition
# (mitcad#4532), nothing falling back; each skipped without its design. One
# test per design (mitcad#4838). 98a29231 has the same items as 24523ade:
# once it has passed with OffsetFaces1 parametric it may go as a repeat,
# with that check named in core/import/docs/f3d-history.md (mitcad#7740).
foreach(plate_feet_design IN ITEMS 98a29231 24523ade)
  add_test(NAME cli.f3d_plate_feet_rounding.${plate_feet_design}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${plate_feet_design}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-plate-feet-rounding-test.cmake")
  set_tests_properties(cli.f3d_plate_feet_rounding.${plate_feet_design} PROPERTIES TIMEOUT 1200
    SKIP_REGULAR_EXPRESSION "f3d plate feet rounding: skipped")
endforeach()
