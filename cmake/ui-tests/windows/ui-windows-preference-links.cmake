# SPDX-License-Identifier: MIT
# A field's preference link (mitcad#3246): the Sketch Palette's Show
# profiles button and a new Extrude's Operation and Distance buttons open
# their settings in Preferences, in English and in Polish, and the sketch
# and the command keep their values. The Linux test's shared input script
# (tools/ui-preference-links-test.sh).
add_test(NAME app.ui-windows-preference-links
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-preference-links-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-preference-links"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-preference-links PROPERTIES TIMEOUT 400)
