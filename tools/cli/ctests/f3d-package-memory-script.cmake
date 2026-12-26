# SPDX-License-Identifier: MIT
# The diagnosis script of a large package's import
# (f3d-reported-package-memory.py, mitcad#5976) on a small one (mitcad#6684):
# its real package takes hours and up to 20 GB, so a fault of the script
# itself would show only there. The synthetic package of
# cli.f3d_references_package_files (an assembly whose bodies are all in the
# two documents it refers to, one of them referring to the other) imported
# once in the default configuration: the script says the peak memory with
# its phase and the one try, names every document with its stored solids
# matched, and opens the saved design again with the bodies, components and
# placed bodies the import left.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_package_memory_script
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-package-memory.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --package "${exchange}/package/Package.f3z" --config default
            --timeout 120 --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-package-memory-script")
  set_tests_properties(cli.f3d_package_memory_script PROPERTIES FIXTURES_REQUIRED cli_f3d_package TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    PASS_REGULAR_EXPRESSION
    "note default: peak memory [0-9.]+ [MG]iB resident at .*note default: 1 tries of the opened design \\(0 retries after a hang\\).*3 of 3 references to other documents linked.*document Packaged part: linked, 1 occurrences; items: none; 1 of 1 stored solids matched.*document Packaged holder: linked, 2 occurrences.*reopened: 2 bodies, 2 of them as the import left them.*reopened: 4 components, 4 of them as the import left them.*reopened: 3 placed bodies, 3 of them as the import left them.*ok   every run ended by itself"
    FAIL_REGULAR_EXPRESSION "FAIL ;Traceback")
endif()
