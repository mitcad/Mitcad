# SPDX-License-Identifier: MIT
# The first configure of an empty folder gives cargo the same commands and
# environment as the second one (W-157): a linker or C compiler that only the
# second one names makes cargo compile every crate again.
#
# A small project made here with the languages of the top-level project(), the
# build's own Corrosion, one crate without dependencies and, after it, a
# folder that enables C, is configured twice; cargo's commands in the two
# build.ninja files are compared. Nothing is compiled but the compilers'
# checks and what Corrosion asks of rustc.
#
#   cmake -DWORK=<folder> -DCORROSION=<its source folder>
#         -DCXX_COMPILER=<compiler> -DNINJA=<program>
#         -P tools/cargo-environment-test.cmake
#
# The ctest repo.cargo-environment (Ninja builds on Linux and macOS).
cmake_minimum_required(VERSION 3.24)

file(READ "${CMAKE_CURRENT_LIST_DIR}/../CMakeLists.txt" top)
if(NOT top MATCHES "\nproject\\(Mitcad[^)]*[ \n]LANGUAGES ([A-Z ]+)\\)")
  message(FATAL_ERROR "no project(Mitcad ... LANGUAGES ...) found in the top-level CMakeLists.txt")
endif()
set(languages "${CMAKE_MATCH_1}")

file(REMOVE_RECURSE "${WORK}")
# (The pinned toolchain, also for a build folder outside the checkout.)
file(COPY "${CMAKE_CURRENT_LIST_DIR}/../rust-toolchain.toml" DESTINATION "${WORK}")
file(WRITE "${WORK}/source/CMakeLists.txt"
  "cmake_minimum_required(VERSION 3.24)\n"
  "project(Environment LANGUAGES ${languages})\n"
  "add_subdirectory(\"${CORROSION}\" corrosion)\n"
  "add_subdirectory(crate)\n"
  "add_subdirectory(later)\n")
file(WRITE "${WORK}/source/crate/CMakeLists.txt" "corrosion_import_crate(MANIFEST_PATH Cargo.toml)\n")
file(WRITE "${WORK}/source/crate/Cargo.toml" [=[
[package]
name = "environment"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["staticlib"]

[workspace]
]=])
file(WRITE "${WORK}/source/crate/src/lib.rs" "")
file(WRITE "${WORK}/source/later/CMakeLists.txt" "enable_language(C)\n")

# configure(<out> <argument>...): cargo's commands after a configure.
function(configure out)
  execute_process(COMMAND "${CMAKE_COMMAND}" -S "${WORK}/source" -B "${WORK}/build" ${ARGN}
    RESULT_VARIABLE status OUTPUT_VARIABLE log ERROR_VARIABLE log)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "the small project does not configure (${status}):\n${log}")
  endif()
  file(STRINGS "${WORK}/build/build.ninja" commands REGEX "COMMAND = .*rustc")
  if(commands STREQUAL "")
    message(FATAL_ERROR "build.ninja has no command of cargo's:\n${log}")
  endif()
  set(${out} "${commands}" PARENT_SCOPE)
endfunction()

# No C compiler is named here: which configure finds it is what is tested.
configure(first -G Ninja "-DCMAKE_MAKE_PROGRAM=${NINJA}" "-DCMAKE_CXX_COMPILER=${CXX_COMPILER}" -DCMAKE_BUILD_TYPE=Debug)
configure(second)
if(NOT first STREQUAL second)
  message(FATAL_ERROR "the second configure changes cargo's commands, so every crate compiles again\n"
                      "(project() enables: ${languages})\nfirst:\n${first}\nsecond:\n${second}")
endif()
message("cargo's commands are the same after the first and the second configure")
