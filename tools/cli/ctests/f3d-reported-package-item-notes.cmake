# SPDX-License-Identifier: MIT
# The reported assembly package's import report lists its linked documents'
# items one by one (mitcad#3736, a follow-up of mitcad#3690;
# f3d-package-item-notes-test.py --reported): one document of the package
# of cli.f3d_reported_package, found by its content id, imported alone with
# the documents it refers to; its own items and each linked document's
# items by outcome are the package's exact counts, each partial item with
# its index, kind and cause, the causes in plain words (skipped without the
# package).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_package_item_notes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-package-item-notes-test.py"
            --reported --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-package-item-notes")
  set_tests_properties(cli.f3d_reported_package_item_notes PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d package item notes: skipped")
endif()
