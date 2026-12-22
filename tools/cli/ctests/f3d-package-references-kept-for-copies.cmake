# SPDX-License-Identifier: MIT
# The documents a package's design refers to keep only what the design's
# copies of them read (mitcad#5976): the synthetic package of
# cli.f3d_references_package_files (an assembly whose bodies are all in the
# two documents it refers to, the holder referring to the part in turn)
# imported with the trace on. Each document's import drops its own
# evaluated history once it is imported (the design's copies evaluate every
# feature again), which the trace says for both, with how many results it
# released; the assembly still links both documents and places its three
# bodies where the plain import places them. Before, every document a
# large package refers to kept its whole evaluated history beside the
# copies to the end of the import.
add_test(NAME cli.import_f3d_package_references_kept_for_copies
  COMMAND mitcad-cli import-f3d "${exchange}/package/Package.f3z")
set_tests_properties(cli.import_f3d_package_references_kept_for_copies PROPERTIES
  FIXTURES_REQUIRED cli_f3d_package
  ENVIRONMENT "MITCAD_IMPORT_TRACE=1"
  PASS_REGULAR_EXPRESSION
  "Packaged part: kept for the copies of it: [1-9][0-9]* evaluated results \\([0-9]+ MiB\\) released; memory .*Packaged holder: kept for the copies of it: [1-9][0-9]* evaluated results \\([0-9]+ MiB\\) released; memory .*documents referred to: 2 linked from their files, 0 not.*Placed bodies: 3.*center of mass \\[55\\.000, 5\\.000, 5\\.000\\].*center of mass \\[5\\.000, 55\\.000, 25\\.000\\].*center of mass \\[5\\.000, 105\\.000, 25\\.000\\]")
