# SPDX-License-Identifier: MIT
# The reference replace faces (mitcad#4376, mitcad#4429;
# f3d-replace-face-test.cmake), found by their content ids in
# MITCAD_F3D_MODELS: a rounded top with the tangent chain on (the rounds
# carried up with it), a block with a slot, faces replaced by a flat and by
# an arc's surface, each by a surface's face; every item parametric with
# every modeling input read and the replace face verified with its inputs
# read; skipped without the designs.
foreach(variant IN ITEMS rounds slot flat arc)
  add_test(NAME cli.f3d_replace_face_${variant}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DVARIANT=${variant}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-replace-face-test.cmake")
  set_tests_properties(cli.f3d_replace_face_${variant} PROPERTIES TIMEOUT 300
    SKIP_REGULAR_EXPRESSION "replace face ${variant}: skipped")
endforeach()
