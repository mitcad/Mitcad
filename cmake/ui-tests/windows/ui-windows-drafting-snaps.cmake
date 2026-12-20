# SPDX-License-Identifier: MIT
# 2D drafting snaps on a drawing's sheet (mitcad#4738): Line's end snapped
# to an intersection, a point tracked from two ends acquired by resting on
# them, END typed at the point prompt for the next click only; each pointer
# move the model's drafting_snap on the sheet's paper space.
add_test(NAME app.ui-windows-drafting-snaps
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-snaps-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-snaps"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-snaps PROPERTIES TIMEOUT 180)
