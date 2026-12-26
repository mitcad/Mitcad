# SPDX-License-Identifier: MIT
# The .sldasm import of projects moved from where they were saved, with two
# parts of one name in two folders (mitcad#6464; the test files of
# mitcad-cli import-sldprt --write-test, cli.sldprt_files): the 10 mm cube
# the assembly uses and a 20 mm one of the same name under versions/. The
# import took the first file its search met, the one under versions/, and
# said nothing.
# - sibling_folder: a sub-assembly in sub/ uses parts/Bracket.sldprt, a
#   folder beside its own: the part is found by the steps between the two
#   as they were saved, so nothing is searched and nothing is warned of.
# - same_name: the part's folder was moved into another: the search by name
#   finds both files, takes the one whose folder is the saved one's and
#   warns that there are several. The list of files says the same.
# Each part lies within the box its assembly stores for it, which the 20 mm
# cube does not.
add_test(NAME cli.import_sldprt_sibling_folder
  COMMAND mitcad-cli import-sldprt "${dir_sldprt}/project/Machine.SLDASM" --check)
set_tests_properties(cli.import_sldprt_sibling_folder PROPERTIES FIXTURES_REQUIRED cli_sldprt
  FAIL_REGULAR_EXPRESSION "warning: "
  PASS_REGULAR_EXPRESSION
  "1 part files \\(1 imported, 0 missing, 0 failed\\), 1 sub-assemblies, 2 occurrences placed.*Bracket\\.sldprt: bodies \\(where it was relative to the assembly\\).*boxes: 1 of 1 parts within their stored boxes.*\npass\n.*volume 1000\\.0")
add_test(NAME cli.import_sldprt_same_name
  COMMAND mitcad-cli import-sldprt "${dir_sldprt}/regrouped/Loose.SLDASM" --check)
set_tests_properties(cli.import_sldprt_same_name PROPERTIES FIXTURES_REQUIRED cli_sldprt PASS_REGULAR_EXPRESSION
  "Bracket\\.sldprt: bodies \\(by name in the assembly's folders\\).*boxes: 1 of 1 parts within their stored boxes.*warning: Bracket\\.sldprt: several files in the folders searched have this name[^\n]*\npass\n.*volume 1000\\.0")
add_test(NAME cli.import_sldprt_same_name_list_files
  COMMAND mitcad-cli import-sldprt "${dir_sldprt}/regrouped/Loose.SLDASM" --list-files)
# (The listing's keys come in alphabetical order.)
set_tests_properties(cli.import_sldprt_same_name_list_files PROPERTIES FIXTURES_REQUIRED cli_sldprt
  PASS_REGULAR_EXPRESSION
  "\"found_by\": \"folder\",[^}]*\"path\": \"[^\"]*new.+parts.+Bracket\\.sldprt\".*\"warnings\": \\[[^]]*several files in the folders searched have this name")
