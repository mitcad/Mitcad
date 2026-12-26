# SPDX-License-Identifier: MIT
# The Simulate workspace's airflow studies (mitcad#6076): an airflow study made
# in the Floating and the Docked layout, its wind set, solved on the
# processor, its pressure, air speed, section and probe shown, and Floating its
# vortices, moving dots and a solve's flow while it runs; the Linux test's
# shared input scripts.
add_test(NAME app.ui-windows-simulate-airflow
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-airflow-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-airflow"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-airflow PROPERTIES TIMEOUT 600)
