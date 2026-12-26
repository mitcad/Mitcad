# SPDX-License-Identifier: MIT
# The .par, .psm and .asm import (mitcad#6766) on its test files (mitcad-cli
# import-par --write-test), documents of our own:
#   Block.par: a 10 mm cube with its name, its green, its blue face and its
#     material, exact and valid; what does not come in is said.
#   Folded.psm: the sheet metal as it is folded, its flat pattern no second
#     body.
#   Changed.par: a base with changes that lead back from it: the base, with
#     its hidden construction surface. Later.par: changes made after the
#     base, which is then not the present state: refused in words.
#   Damaged.par, Cut.par, Newer.par, Family.asm, Source.asm: each refused
#     with its reason in words.
#   Top.asm: components, a sub-assembly, a repeated, a hidden and a
#     suppressed occurrence, the placements, a file that is not there, an
#     assembly inside itself; --list-files names the files without importing;
#     --search finds a file elsewhere. Whole.asm: nothing missing, --check
#     passes.
set(dir_par "${CMAKE_CURRENT_BINARY_DIR}/par")
add_test(NAME cli.par_files COMMAND mitcad-cli import-par --write-test "${dir_par}")
set_tests_properties(cli.par_files PROPERTIES FIXTURES_SETUP cli_par)
function(mitcad_import_par_test name expected)
  add_test(NAME cli.import_par_${name} COMMAND mitcad-cli import-par ${ARGN})
  set_tests_properties(cli.import_par_${name} PROPERTIES FIXTURES_REQUIRED cli_par
    PASS_REGULAR_EXPRESSION "${expected}")
endfunction()
mitcad_import_par_test(component
  "Imported Block\\.par \\(version 219\\): 1 bodies \\(0 hidden\\), material Steel.*BlockBody: valid solid, 6 faces, volume 1000\\.000 mm³, box \\(-?0\\.000, -?0\\.000, -?0\\.000\\) to \\(10\\.000, 10\\.000, 10\\.000\\), color \\(0\\.000, 0\\.750, 0\\.250\\), 2 faces colored.*every solid valid: pass.*warning: the feature history was not brought in.*pass"
  "${dir_par}/Block.par" --save "${dir_par}/Block.mitcad" --check)
mitcad_import_par_test(sheet_metal
  "Imported Folded\\.psm \\(version 219\\): 1 bodies.*FoldedBody: valid solid, 6 faces, volume 8000\\.000 mm³.*warning: the flat pattern was not brought in.*pass"
  "${dir_par}/Folded.psm" --check)
mitcad_import_par_test(base_and_change
  "Imported Changed\\.par \\(version 219\\): 2 bodies \\(1 hidden\\).*ChangedBody: valid solid, 6 faces, volume 8000\\.000 mm³.*HelperSurface: valid sheet, 1 faces.*pass"
  "${dir_par}/Changed.par" --check)
mitcad_import_par_test(later_change
  "Later\\.par: the file keeps the last changes to its bodies apart from them, which this import does not read"
  "${dir_par}/Later.par")
mitcad_import_par_test(damaged_bodies
  "Damaged\\.par: the stored bodies are damaged or cut short" "${dir_par}/Damaged.par")
mitcad_import_par_test(damaged_file
  "Cut\\.par: the file is damaged or cut short" "${dir_par}/Cut.par")
mitcad_import_par_test(unknown_version
  "Newer\\.par: the stored bodies are damaged or cut short \\(the file is of version 225; this import has been tested with version 219\\)"
  "${dir_par}/Newer.par")
mitcad_import_par_test(family
  "Family\\.asm: the file holds a family of assemblies, which this import does not read"
  "${dir_par}/Family.asm")
mitcad_import_par_test(other_asm
  "Source\\.asm: it is another kind of file with the same name ending" "${dir_par}/Source.asm")
mitcad_import_par_test(assembly
  "Imported Top\\.asm \\(version 219\\): 4 component files \\(3 imported, 1 missing, 0 failed\\), 1 sub-assemblies, 6 occurrences placed \\(1 hidden\\), 1 suppressed.*Block\\.par: bodies \\(beside the assembly\\).*Gone\\.par: missing \\(not found\\).*occurrence of Block at \\(0\\.000, 0\\.000, 0\\.000\\) mm.*occurrence of Block at \\(100\\.000, 200\\.000, 300\\.000\\) mm, x axis \\(0\\.000, 1\\.000, 0\\.000\\), z axis \\(0\\.000, 0\\.000, 1\\.000\\), hidden.*occurrence of Folded at \\(0\\.000, 0\\.000, 50\\.000\\) mm.*occurrence of Plate at \\(30\\.000, 0\\.000, 0\\.000\\) mm.*occurrence of Unit at \\(0\\.000, 40\\.000, 0\\.000\\) mm.*boxes: 3 of 3 components within their stored boxes.*warning: Unit: the assembly contains itself.*warning: the feature history was not brought in.*warning: the flat pattern was not brought in.*warning: the relationships between the assembly's components were not brought in"
  "${dir_par}/Top.asm" --save "${dir_par}/Top.mitcad")
mitcad_import_par_test(whole_assembly
  "1 component files \\(1 imported, 0 missing, 0 failed\\), 0 sub-assemblies, 2 occurrences placed \\(0 hidden\\), 0 suppressed.*boxes: 1 of 1 components.*pass"
  "${dir_par}/Whole.asm" --check)
# The listing's keys come in alphabetical order: found_by before name.
mitcad_import_par_test(list_files
  "\"found_by\": \"missing\",[^}]*\"name\": \"Gone\\.par\".*\"missing\": 1"
  "${dir_par}/Top.asm" --list-files)
# The reported files (GitHub #1183; par-reported-test.py), found by their
# content ids under MITCAD_MITCAD_REPORTED (skipped without them): each
# component a closed valid solid of the volume and box worked out apart from
# MitCad; the assembly's six occurrences, their placements and the distance
# between two of them.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case IN ITEMS components assembly)
    add_test(NAME cli.par_reported_${case}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/par-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/par-reported-${case}" --case ${case})
    set_tests_properties(cli.par_reported_${case} PROPERTIES TIMEOUT 300
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "par reported ${case}: skipped")
  endforeach()
endif()
