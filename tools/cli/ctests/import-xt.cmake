# SPDX-License-Identifier: MIT
# The XT import (mitcad#5979) on its test files (mitcad-cli import-xt
# --write-test): a 10 mm cube in the text form (.x_t) and in neutral binary
# (.x_b), each an exact valid solid of 1000 mm³ with its red face; a
# cylinder of radius 5 mm and 40 mm in both forms (the binary one named in
# upper case); an assembly of two instances of one named cube (as text and
# as binary): one component Block with two occurrences, 100 mm along x and,
# a quarter turn about z, 50 mm along y and 20 mm up; a cube with a face on
# foreign geometry, which shows in the import's warnings; and a file of the
# machine-dependent binary form, refused with its reason.
set(dir_xt "${CMAKE_CURRENT_BINARY_DIR}/xt")
add_test(NAME cli.xt_files COMMAND mitcad-cli import-xt --write-test "${dir_xt}")
set_tests_properties(cli.xt_files PROPERTIES FIXTURES_SETUP cli_xt)
add_test(NAME cli.import_xt_text
  COMMAND mitcad-cli import-xt "${dir_xt}/Cube.x_t" --save "${dir_xt}/Cube-text.mitcad" --check)
set_tests_properties(cli.import_xt_text PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "Imported Cube\\.x_t \\(text form, modeler version 2501213\\): 1 bodies.*Cube: valid solid, 6 faces, volume 1000\\.000 mm³, 1 faces colored.*holds its own geometry: pass.*pass")
add_test(NAME cli.import_xt_binary
  COMMAND mitcad-cli import-xt "${dir_xt}/Cube.x_b" --save "${dir_xt}/Cube-binary.mitcad" --check)
set_tests_properties(cli.import_xt_binary PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "Imported Cube\\.x_b \\(neutral binary, modeler version 2501213\\): 1 bodies.*Cube: valid solid, 6 faces, volume 1000\\.000 mm³, 1 faces colored.*pass")
add_test(NAME cli.import_xt_cylinder_text
  COMMAND mitcad-cli import-xt "${dir_xt}/Cylinder.x_t" --check)
set_tests_properties(cli.import_xt_cylinder_text PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "\\(text form, modeler version 2501213\\): 1 bodies.*Cylinder: valid solid, 3 faces, volume 3141\\.59")
add_test(NAME cli.import_xt_cylinder_binary
  COMMAND mitcad-cli import-xt "${dir_xt}/Cylinder.X_B" --check)
set_tests_properties(cli.import_xt_cylinder_binary PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "\\(neutral binary, modeler version 2501213\\): 1 bodies.*Cylinder: valid solid, 3 faces, volume 3141\\.59")
foreach(xt_form IN ITEMS x_t x_b)
  add_test(NAME cli.import_xt_assembly_${xt_form}
    COMMAND mitcad-cli import-xt "${dir_xt}/Frame.${xt_form}" --save "${dir_xt}/Frame-${xt_form}.mitcad" --check)
  set_tests_properties(cli.import_xt_assembly_${xt_form} PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
    "an assembly of 1 parts, 0 sub-assemblies, 2 occurrences placed.*component Block: part, 2 occurrences.*occurrence of Block at \\(100\\.000, 0\\.000, 0\\.000\\) mm, x axis \\(1\\.000, 0\\.000, 0\\.000\\), z axis \\(0\\.000, 0\\.000, 1\\.000\\).*occurrence of Block at \\(0\\.000, 50\\.000, 20\\.000\\) mm, x axis \\(0\\.000, 1\\.000, 0\\.000\\), z axis \\(0\\.000, 0\\.000, 1\\.000\\).*Block: valid solid, 6 faces, volume 1000\\.000 mm³, 1 faces colored.*every instance placed: pass.*pass")
endforeach()
add_test(NAME cli.import_xt_not_read_warning
  COMMAND mitcad-cli import-xt "${dir_xt}/Foreign.x_t")
set_tests_properties(cli.import_xt_not_read_warning PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "warning: Foreign: not read: a face's surface: foreign geometry")
add_test(NAME cli.import_xt_machine_dependent
  COMMAND mitcad-cli import-xt "${dir_xt}/Machine.x_b")
set_tests_properties(cli.import_xt_machine_dependent PROPERTIES FIXTURES_REQUIRED cli_xt PASS_REGULAR_EXPRESSION
  "Machine\\.x_b: the XT data cannot be read: not neutral binary XT data \\(a machine-dependent binary form\\)")
