# SPDX-License-Identifier: MIT
# A package's import report lists the items of its linked documents one by
# one (mitcad#3690; f3d-package-item-notes-test.py): the smaller corpus
# package under MITCAD_F3D_CORPUS, found by its content id, imported with
# its JSON report; each linked document's entry lists as many items as it
# counts, each with its index, name, kind and outcome, the partial and
# fallback ones with their causes in words, and the text names each partial
# item under its document (skipped without the package).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_package_item_notes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-package-item-notes-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-package-item-notes")
  set_tests_properties(cli.f3d_package_item_notes PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d package item notes: skipped")
endif()
