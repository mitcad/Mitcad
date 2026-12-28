# SPDX-License-Identifier: MIT
# Input-driven, with mouse and keyboard messages posted to the window: sketch,
# extrude, fillet, autosave and recovery, save, open, STEP export and import
# (workflow); versions, prints and a remote of a saved design
# (workflow-versions); Helix, Hole, joints and Extrude's profile clicks
# (workflow-features); 3D Print's panel (workflow-print).
foreach(mitcad_workflow_test IN ITEMS workflow workflow-versions workflow-features workflow-print)
  add_test(NAME "app.ui-windows-${mitcad_workflow_test}"
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-${mitcad_workflow_test}-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-${mitcad_workflow_test}"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("app.ui-windows-${mitcad_workflow_test}" PROPERTIES TIMEOUT 300)
endforeach()
