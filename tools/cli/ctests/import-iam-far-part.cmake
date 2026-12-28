# SPDX-License-Identifier: MIT
# An .iam assembly with a part 26 000 km from the rest (mitcad#7093; the
# test project's far.iam, written by cli.iam_files:
# mitcad_ipt::testassembly::far_assembly): the import's one warning in
# words, the far component in its JSON report and its notice's places, its
# placement kept, and that the placements could not be compared where the
# file keeps no display transforms (import-iam-far-part-test.cmake).
add_test(NAME cli.import_iam_far_part
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DASSEMBLY=${exchange}/iam/far.iam"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/import-iam-far-part"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/import-iam-far-part-test.cmake")
set_tests_properties(cli.import_iam_far_part PROPERTIES FIXTURES_REQUIRED cli_iam TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.import_iam_far_part APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
