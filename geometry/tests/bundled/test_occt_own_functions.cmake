# SPDX-License-Identifier: MIT
# Each OCCT library the build links calls its own copies of the functions it
# defines, never the application's (mitcad#2881, Linux): the port links them
# with -Bsymbolic-functions (third_party/vcpkg-ports/README.md). A script
# over the libraries' dynamic relocations; no program of the bundle runs.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND TARGET TKernel)
  add_test(NAME geometry.occt-own-functions
    COMMAND bash "${PROJECT_SOURCE_DIR}/tools/occt-own-functions-test.sh" "$<TARGET_FILE_DIR:TKernel>")
elseif(APPLE AND TARGET TKernel)
  add_test(NAME geometry.occt-own-functions
    COMMAND bash "${PROJECT_SOURCE_DIR}/tools/occt-own-functions-macos.sh"
      "$<TARGET_FILE_DIR:TKernel>" "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>")
endif()
