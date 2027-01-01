# SPDX-License-Identifier: MIT
# The first and the second configure of an empty folder give cargo the same
# environment (W-157), or the second build compiles every crate again: a small
# project with the top-level project()'s languages and the build's Corrosion
# (tools/cargo-environment-test.cmake). Where build.ninja holds the commands;
# with MSVC Corrosion sets no linker.
if(CMAKE_GENERATOR STREQUAL "Ninja" AND NOT CMAKE_HOST_WIN32)
  add_test(NAME repo.cargo-environment
    COMMAND "${CMAKE_COMMAND}" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/cargo-environment"
            "-DCORROSION=${corrosion_SOURCE_DIR}" "-DCXX_COMPILER=${CMAKE_CXX_COMPILER}"
            "-DNINJA=${CMAKE_MAKE_PROGRAM}"
            -P "${PROJECT_SOURCE_DIR}/tools/cargo-environment-test.cmake")
  # (The files the script reads: a check runs the test again when they change.)
  set_tests_properties(repo.cargo-environment PROPERTIES TIMEOUT 120
    REQUIRED_FILES "${PROJECT_SOURCE_DIR}/CMakeLists.txt;${PROJECT_SOURCE_DIR}/rust-toolchain.toml")
endif()
