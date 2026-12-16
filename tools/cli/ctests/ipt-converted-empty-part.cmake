# SPDX-License-Identifier: MIT
# A part file of an assembly converted from a building model whose
# conversion read no geometry, one of the owner's own parts found by its
# content id under MITCAD_IPT_CORPUS or MITCAD_IAM_CORPUS (mitcad#5113;
# ipt-converted-empty-part-test.cmake): imported through the real path,
# no design history to replay, no bodies and none failed, geometry "none"
# with the warning that says why; skipped without the file.
add_test(NAME cli.ipt_converted_empty_part
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/ipt-converted-empty-part"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/ipt-converted-empty-part-test.cmake")
set_tests_properties(cli.ipt_converted_empty_part PROPERTIES TIMEOUT 300
  SKIP_REGULAR_EXPRESSION "ipt converted empty part: skipped")
