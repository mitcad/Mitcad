# SPDX-License-Identifier: MIT
# The documents a package's design refers to keep only what the design's
# copies of them read (mitcad#5976): the synthetic package of
# cli.f3d_references_package_files (an assembly whose bodies are all in the
# two documents it refers to, the holder referring to the part in turn)
# imported with the trace on. Each document's import keeps the results of
# its features for the design's copies, which take them (mitcad#6081: the
# part's in both copies of it, none of its features evaluated again), and
# drops what else its import evaluated, which the trace says for both; the
# assembly still links both documents and places its three bodies where the
# plain import places them. Before mitcad#5976, every document a large
# package refers to kept everything its import tried beside the copies to
# the end of the import.
add_test(NAME cli.import_f3d_package_references_kept_for_copies
  COMMAND mitcad-cli import-f3d "${exchange}/package/Package.f3z")
set_tests_properties(cli.import_f3d_package_references_kept_for_copies PROPERTIES
  FIXTURES_REQUIRED cli_f3d_package
  ENVIRONMENT "MITCAD_IMPORT_TRACE=1"
  PASS_REGULAR_EXPRESSION
  "Packaged part: kept for the copies of it: the results of [1-9][0-9]* features; [0-9]+ other evaluated results \\([0-9]+ MiB\\) released; memory .*Packaged holder: kept for the copies of it: the results of [1-9][0-9]* features; [0-9]+ other evaluated results \\([0-9]+ MiB\\) released; memory .*: [1-9][0-9]* results taken from its document; .*documents referred to: 2 linked from their files, 0 not.*Placed bodies: 3.*center of mass \\[55\\.000, 5\\.000, 5\\.000\\].*center of mass \\[5\\.000, 55\\.000, 25\\.000\\].*center of mass \\[5\\.000, 105\\.000, 25\\.000\\]")
