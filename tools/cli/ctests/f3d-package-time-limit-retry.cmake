# SPDX-License-Identifier: MIT
# A linked package run again after its time limit (mitcad#5892): the
# synthetic package of cli.f3d_references_package_files (an assembly whose
# bodies are all in the two documents it refers to) imported with
# `--hang-limit 0.5 --time-limit 0.001` while its first try stalls before
# its first item (MITCAD_IMPORT_STALL=first). The try run again keeps the
# limit's one deadline, which is over, rather than starting it again, and
# replays the timeline with its modelling items taking the file's bodies
# instead of the stored bodies alone (which would leave the assembly
# empty): the report says both, the trace gives each phase with its
# memory and the save, and the saved design reopens with the three bodies
# placed in their occurrences, the same design (components, occurrences,
# placements, features) as the package's import without a stall or a
# limit (mitcad-cli diff).
add_test(NAME cli.import_f3d_package_time_limit_retry
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DPACKAGE=${exchange}/package/Package.f3z"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-package-time-limit-retry"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-package-time-limit-retry-test.cmake")
set_tests_properties(cli.import_f3d_package_time_limit_retry PROPERTIES FIXTURES_REQUIRED cli_f3d_package
  TIMEOUT 300)
