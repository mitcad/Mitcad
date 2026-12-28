# SPDX-License-Identifier: MIT
# Assembly instructions made with add_assembly_instructions (mitcad#7285,
# assembly-instructions-test.py): the pages of a small cabinet with screws,
# written to PDF with a page each; four steps on a page; the pages in the
# explode view's new order; a step whose part nobody can see told by its
# name. Needs git (the screws' library is made and fetched in the test's
# folder).
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.assembly_instructions
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/assembly-instructions-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --generator "${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
            --work "${CMAKE_CURRENT_BINARY_DIR}/assembly-instructions")
  set_tests_properties(cli.assembly_instructions PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  # Pictures of its pages in color and in black and white, kept in the
  # test's folder (assembly-instructions-look-test.py), where poppler's
  # pdftoppm is there.
  find_program(MITCAD_PDFTOPPM pdftoppm)
  if(MITCAD_PDFTOPPM)
    add_test(NAME cli.assembly_instructions_look
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/assembly-instructions-look-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --generator "${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
              --pdftoppm "${MITCAD_PDFTOPPM}"
              --work "${CMAKE_CURRENT_BINARY_DIR}/assembly-instructions-look")
    set_tests_properties(cli.assembly_instructions_look PROPERTIES TIMEOUT 100
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()
