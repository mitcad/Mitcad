# SPDX-License-Identifier: MIT
# Patterns of Features that repeat a surface loft, with the real kernel
# (mitcad#4151, mitcad#4049): the reported case rebuilt with commands (two
# sketches of an open curve each and a Surface Loft of them), then a
# Circular Pattern of the loft (Quantity 4, 360 deg) and a Rectangular one
# (Quantity 3), each with Adjust and with Identical: in the preview and
# after OK one surface body per copy, each a valid sheet where its copy
# goes. The circular part saves the rebuilt design in its directory and
# opens it again. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_surface_loft_pattern.cpp)
foreach(part IN ITEMS circular rectangular)
  add_test(NAME core.surface_loft_pattern.${part}
           COMMAND test_core_bridge surface_loft_pattern ${part}
                   "${CMAKE_CURRENT_BINARY_DIR}/surface-loft-pattern-files/${part}")
  set_tests_properties(core.surface_loft_pattern.${part} PROPERTIES TIMEOUT 300)
endforeach()
