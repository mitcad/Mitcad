# SPDX-License-Identifier: MIT
# The NACA families of airfoils with the real kernel (mitcad#6187;
# airfoil-families-test.py), through mitcad-cli mcp: a section of each
# family closes one region of the area its formulas give and is extruded;
# one airfoil goes through all the families while the extrusion's faces keep
# their names, and is saved and reopened; a wing from a five-digit root to a
# 6A-series tip, linked by formulas, has the volume of its sections, keeps a
# hole in its tip through other families, and refuses a trailing edge too
# thin for it.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.airfoil_families
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/airfoil-families-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/airfoil-families")
  set_tests_properties(cli.airfoil_families PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
