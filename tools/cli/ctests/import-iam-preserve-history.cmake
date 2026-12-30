# SPDX-License-Identifier: MIT
# Preserve parametric history in an assembly's parts (mitcad#7372), on the
# test project's assembly (cli.iam_files): a part whose replay fails as a
# whole is a part that failed, with the reason, and its stored bodies do not
# come in instead (as they do with --history alone,
# cli.import_iam_history_fallback).
add_test(NAME cli.import_iam_preserve_history
  COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --preserve-history)
set_tests_properties(cli.import_iam_preserve_history PROPERTIES FIXTURES_REQUIRED cli_iam TIMEOUT 100
  ENVIRONMENT "MITCAD_TEST_IAM_REPLAY_FAIL=cube.ipt"
  FAIL_REGULAR_EXPRESSION "bodies only: the replay failed"
  PASS_REGULAR_EXPRESSION
  "4 part files \\(2 imported, 1 missing, 1 failed.*failed: MITCAD_TEST_IAM_REPLAY_FAIL names it")
