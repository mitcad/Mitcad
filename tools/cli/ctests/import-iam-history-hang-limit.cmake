# SPDX-License-Identifier: MIT
# The .iam import with the parts' design history and the app's hang limit
# (mitcad#5352's `import-iam --hang-limit`, mitcad#6045), on the test
# project's assembly (cli.iam_files): the option is taken and passed to each
# part's replay, the cube replayed and the pair as its stored bodies, and no
# kernel call counts as hung. This stands in the regular suite for the
# reporter's whole assembly of mitcad#5375, which is a diagnosis script run
# by hand (tools/cli/iam-history-reported-test.py), not a ctest; the facts
# it found have narrow tests: cli.import_iam_nested (the stack overflow of
# mitcad#4325), cli.ipt_revolve_guessed_axis_reported (mitcad#5352),
# cli.ipt_first_join_reported and cli.ipt_circular_step_reported
# (mitcad#6011), cli.import_iam_history_fallback (a part whose replay
# fails comes in as its stored bodies with its reason).
add_test(NAME cli.import_iam_history_hang_limit
  COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --history --hang-limit 90)
set_tests_properties(cli.import_iam_history_hang_limit PROPERTIES FIXTURES_REQUIRED cli_iam TIMEOUT 300
  ENVIRONMENT "MITCAD_IMPORT_TRACE=1"
  FAIL_REGULAR_EXPRESSION "the geometry kernel did not return"
  PASS_REGULAR_EXPRESSION
  "part [123] of 3: cube\\.ipt: replayed in [0-9.]+ s.*parts with their design history: 1 replayed, 2 as their stored bodies.*cube\\.ipt [^\n]*features 2 parametric. replayed: 2 items, [0-9]+ verified")
