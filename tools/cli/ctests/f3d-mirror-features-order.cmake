# SPDX-License-Identifier: MIT
# A mirror of a join and a cut through it, its copies in timeline order
# (mitcad#4910, mitcad#4978; f3d-mirror-features-order-test.cmake): two
# versions of one design found by their content ids in MITCAD_F3D_BACKUP or
# MITCAD_F3D_CORPUS, Mirror3 parametric and verified from the features'
# mirror, without a retry and without the file's bodies brought in after
# it; each skipped without its design. Extrude43, the mirrored join, with
# its profiles read as decoded (mitcad#5027). One test per design, as each
# import takes minutes.
foreach(mirror_order_design IN ITEMS de7b8b9d a9e82a9a)
  add_test(NAME cli.f3d_mirror_features_order.${mirror_order_design}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${mirror_order_design}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-mirror-features-order"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-mirror-features-order-test.cmake")
  set_tests_properties(cli.f3d_mirror_features_order.${mirror_order_design} PROPERTIES TIMEOUT 1800
    SKIP_REGULAR_EXPRESSION "f3d mirror features order: skipped")
endforeach()
