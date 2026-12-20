# SPDX-License-Identifier: MIT
# The pictures of 2D drafting's user interfaces for a look review
# (mitcad#5347), one test per theme and layout: the drafting UI tests run
# again with their `look` steps saving pictures. Skipped (77) unless
# MITCAD_DRAFTING_LOOK names the pictures' folder (or is 1: under the
# test's own folder).
foreach(look_theme light dark)
  foreach(look_chrome floating docked)
    add_test(NAME app.ui-windows-drafting-look-${look_theme}-${look_chrome}
      COMMAND powershell -NoProfile -ExecutionPolicy Bypass
              -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-look-test.ps1"
              -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
              -Theme ${look_theme} -Chrome ${look_chrome}
              -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-look"
              -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
    set_tests_properties(app.ui-windows-drafting-look-${look_theme}-${look_chrome} PROPERTIES
      TIMEOUT 4800 SKIP_RETURN_CODE 77)
  endforeach()
endforeach()
