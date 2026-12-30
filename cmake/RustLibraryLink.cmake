# SPDX-License-Identifier: MIT
# The Rust static library (libmitcad_ffi.a) in the build folder is a hard
# link to cargo's file, not a copy of it (mitcad#7757).
#
# Corrosion copies what cargo built from <build>/cargo into the build folder
# of the crate (`cmake -E copy_if_different`). The library is 6.8 GB in a
# Linux debug build, so every build that changed Rust code wrote it a second
# time. Where the build folder is on a file server that other machines work
# on, they waited meanwhile: UI tests of 10 s took 100 s.
#
# Corrosion has no option for it. Its function that adds the copy is defined
# again here; CMake keeps the first definition with one more underscore
# before the name, and everything but this library goes there. Include it
# right after Corrosion, whose version is pinned (the top-level
# CMakeLists.txt); a new version is checked against this.
#
# Windows hosts, and generators with several configurations, keep the copy.
include_guard(GLOBAL)

if(NOT COMMAND _corrosion_copy_byproduct_deferred)
  message(FATAL_ERROR "Corrosion adds its copies in another way now: see cmake/RustLibraryLink.cmake")
endif()

set(MITCAD_LINK_OR_COPY "${CMAKE_CURRENT_LIST_DIR}/LinkOrCopy.cmake"
  CACHE INTERNAL "The script that gives cargo's library its name in the build folder")

function(_corrosion_copy_byproduct_deferred target_name output_dir_prop_names cargo_build_dir file_names)
  get_property(multi_config GLOBAL PROPERTY GENERATOR_IS_MULTI_CONFIG)
  # A folder of its own set for the library: Corrosion's own way finds it.
  set(own_folder FALSE)
  foreach(property IN LISTS output_dir_prop_names)
    get_target_property(folder "${target_name}" "${property}")
    if(folder)
      set(own_folder TRUE)
    endif()
  endforeach()
  if(NOT target_name STREQUAL "mitcad_ffi" OR CMAKE_HOST_WIN32 OR multi_config OR own_folder)
    __corrosion_copy_byproduct_deferred("${target_name}" "${output_dir_prop_names}"
                                        "${cargo_build_dir}" "${file_names}")
    return()
  endif()
  foreach(file IN LISTS file_names)
    add_custom_command(TARGET _cargo-build_${target_name} POST_BUILD
      COMMAND "${CMAKE_COMMAND}" "-DSOURCE=${cargo_build_dir}/${file}"
              "-DTARGET=${CMAKE_CURRENT_BINARY_DIR}/${file}" -P "${MITCAD_LINK_OR_COPY}"
      BYPRODUCTS "${CMAKE_CURRENT_BINARY_DIR}/${file}"
      COMMENT "Linking ${file} into ${CMAKE_CURRENT_BINARY_DIR}"
      VERBATIM)
  endforeach()
endfunction()
