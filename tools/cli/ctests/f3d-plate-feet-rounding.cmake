# SPDX-License-Identifier: MIT
# A plate's underside rounded along the conical feet of bosses and a
# bracket's side rounded along a bevel (mitcad#4481;
# f3d-plate-feet-rounding-test.cmake), the design and its earlier copy found
# by their content ids in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Fillet3
# and Fillet1 parametric and verified without a retry, the suppressed
# Thread1 with its definition (mitcad#4532), OffsetFaces1 past every
# removal of its roundings (parametric, or falling back only where they are
# made again, its row and the layers made printed, mitcad#5411), nothing
# else falling back;
# each skipped without its design. One test per design
# (mitcad#4838): the two imports one after the other took 520 to 620 s in
# one test, each about half of it. Labelled every-check (mitcad#5411): while
# OffsetFaces1 falls back the tests pass and follow the ticket by what each
# run prints and writes, so a pass with the same sources does not skip them
# (bundle dev-1283's second check did).
foreach(plate_feet_design IN ITEMS 98a29231 24523ade)
  add_test(NAME cli.f3d_plate_feet_rounding.${plate_feet_design}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${plate_feet_design}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-plate-feet-rounding-test.cmake")
  set_tests_properties(cli.f3d_plate_feet_rounding.${plate_feet_design} PROPERTIES TIMEOUT 1200
    SKIP_REGULAR_EXPRESSION "f3d plate feet rounding: skipped" LABELS every-check)
endforeach()
