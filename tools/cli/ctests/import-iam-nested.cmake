# SPDX-License-Identifier: MIT
# An .iam assembly nested deeper than the import follows sub-assemblies
# (mitcad#4325; the test project's nested/ chain, written by cli.iam_files:
# mitcad_ipt::testassembly::write_nested_assemblies): level-00.iam to
# level-40.iam, each placing the next level and then a part, the 10 mm cube
# with its design. Imported with the parts' design history on a 1 MiB
# main-thread stack, the stack the import process's main thread has on
# Windows, where a part ten sub-assemblies deep overflowed it and ended the
# import process: the import completes, the levels down to the depth limit
# placed (33 assemblies of two occurrences each), the level below it an
# empty component with the warning that says why, and the part replayed
# where the walk first meets it, at the deepest level. On Linux and macOS
# the shell lowers the stack limit to 1 MiB before it runs mitcad-cli; on
# Windows the command line tool's main thread has 1 MiB already. The
# listing of the same assembly's files walks the same levels.
set(mitcad_nested_assembly "${exchange}/iam/nested/level-00.iam")
if(WIN32)
  add_test(NAME cli.import_iam_nested
    COMMAND mitcad-cli import-iam "${mitcad_nested_assembly}" --history)
  add_test(NAME cli.import_iam_nested_list_files
    COMMAND mitcad-cli import-iam "${mitcad_nested_assembly}" --list-files)
else()
  add_test(NAME cli.import_iam_nested
    COMMAND sh -c "ulimit -S -s 1024 && exec \"$0\" import-iam \"$1\" --history"
            "$<TARGET_FILE:mitcad-cli>" "${mitcad_nested_assembly}")
  add_test(NAME cli.import_iam_nested_list_files
    COMMAND sh -c "ulimit -S -s 1024 && exec \"$0\" import-iam \"$1\" --list-files"
            "$<TARGET_FILE:mitcad-cli>" "${mitcad_nested_assembly}")
endif()
set_tests_properties(cli.import_iam_nested PROPERTIES FIXTURES_REQUIRED cli_iam TIMEOUT 600
  PASS_REGULAR_EXPRESSION
  "Imported assembly level-00\\.iam: 66 occurrences placed \\(0 suppressed, 0 hidden, 0 of missing files, 0 not placed\\). 1 part files \\(1 imported, 0 missing, 0 failed. 1 identities confirmed, 0 differ\\), 33 sub-assemblies.*parts with their design history: 1 replayed, 0 as their stored bodies.*part [^\n]*nested-part\\.ipt [^\n]*imported: 1 bodies \\(1 valid, 0 not built\\). features 2 parametric.*warning: [^\n]*level-33\\.iam: sub-assemblies nested too deeply")
set_tests_properties(cli.import_iam_nested_list_files PROPERTIES FIXTURES_REQUIRED cli_iam TIMEOUT 300
  PASS_REGULAR_EXPRESSION
  "Files of assembly level-00\\.iam: 0 missing\n.*assembly [^\n]*level-33\\.iam: relative to the assembly")
