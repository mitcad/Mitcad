# SPDX-License-Identifier: MIT
# MitCad's Pro and Enterprise libraries in Insert from Library (mitcad#6093,
# mitcad#7159): the shared steps of tools/ui-subscriber-library-test.sh
# against mitcad-cli's stand-in service: the check box takes a Pro library on
# this computer out of the list and brings it back without a download, its
# component in the design gets another size meanwhile, and MitCad Cloud's
# switch off lists it as any other.
add_test(NAME app.ui-windows-subscriber-library
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-subscriber-library-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-subscriber-library"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-subscriber-library PROPERTIES TIMEOUT 300)
