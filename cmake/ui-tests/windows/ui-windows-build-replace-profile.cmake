# SPDX-License-Identifier: MIT
# Replace Component on a placed profile (mitcad#7465): a profile on another
# one's side replaced by a library's wider profile in its place, and the Cut
# List with it. The Linux test's shared input script
# (tools/ui-build-replace-profile-test.sh,
# tools/ui-scripts/build-replace-profile.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1, which makes the library with mitcad-cli
# and fetches it from a local git repository.
add_test(NAME app.ui-windows-build-replace-profile
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name build-replace-profile
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-replace-profile"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-replace-profile PROPERTIES TIMEOUT 600)
