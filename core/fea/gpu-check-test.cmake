# SPDX-License-Identifier: MIT
# The rules of gpu-check.cmake without a GPU (mitcad#5694), the ctest
# core.fea_gpu_rules:
#
#   cmake -DWORK=<folder> -P gpu-check-test.cmake
#
# gpu-check.cmake runs with a stand-in for core/cargo-tests.cmake (this
# file again, with STAND_IN set) that appends the rows a comparison would,
# and on Linux with ROOT naming a folder that holds a machine's files (the
# Vulkan loader, driver manifests, device nodes, driver versions). Checked:
# when it is skipped, which requirement it finds, and that its verdict
# counts criterion 4 only for hardware adapters within the limit.
cmake_minimum_required(VERSION 3.24)

if(DEFINED STAND_IN)
  # The stand-in: cmake -DLIST= -DTEST_NAME= -P <this> -- run <package> …
  # GPU_CHECK_ROWS: the rows of core.fea and of core.tetmesh, "&" between.
  set(package "")
  foreach(k RANGE 1 ${CMAKE_ARGC})
    if("${CMAKE_ARGV${k}}" MATCHES "^mitcad-(fea|tetmesh)$")
      set(package "${CMAKE_MATCH_1}")
    endif()
  endforeach()
  string(REPLACE "&" ";" rows "$ENV{GPU_CHECK_ROWS}")
  if(package STREQUAL "fea")
    list(GET rows 0 row)
  else()
    list(GET rows 1 row)
  endif()
  if(NOT row STREQUAL "none")
    file(APPEND "$ENV{MITCAD_FEA_GPU_RECORD}" "| ${package} | ${row} |\n")
  endif()
  if(row MATCHES "NO$")
    message(FATAL_ERROR "over the limit")
  endif()
  return()
endif()

set(check "${CMAKE_CURRENT_LIST_DIR}/gpu-check.cmake")
set(wrong "")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/stand-in.cmake" "set(STAND_IN ON)\ninclude(\"${CMAKE_CURRENT_LIST_FILE}\")\n")
foreach(variable VK_DRIVER_FILES VK_ICD_FILENAMES WGPU_BACKEND)
  unset(ENV{${variable}})
endforeach()

# Runs the check with MITCAD_FEA_REQUIRE_GPU=`require` on the machine
# `root` with `rows`; it must end as `ends` (passed, failed) and its output
# hold every text after that.
function(expect name require root rows ends)
  set(ENV{MITCAD_FEA_REQUIRE_GPU} "${require}")
  set(ENV{GPU_CHECK_ROWS} "${rows}")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -DLIST=unused "-DRUNNER=${WORK}/stand-in.cmake"
            "-DRECORD=${WORK}/${name}.md" "-DROOT=${root}" ${crates} -P "${check}"
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE output)
  set(ended passed)
  if(NOT result EQUAL 0)
    set(ended failed)
  endif()
  # CMake wraps an error's lines.
  string(REGEX REPLACE "[ \n]+" " " output "${output}")
  set(missing "")
  foreach(text IN LISTS ARGN)
    string(FIND "${output}" "${text}" at)
    if(at EQUAL -1)
      string(APPEND missing " [${text}]")
    endif()
  endforeach()
  if(NOT ended STREQUAL ends OR NOT missing STREQUAL "")
    message("${name}: ${ended}, expected ${ends}; missing:${missing}\n${output}\n")
    set(wrong "${wrong}${name} " PARENT_SCOPE)
  endif()
endfunction()

set(gpu "NVIDIA GeForce RTX 3060 (Vulkan) | hardware GPU | 1875 unknowns")
set(emulated "llvmpipe (LLVM 19.1.1, 256 bits) (Vulkan, emulated on the CPU) | software, emulated on the CPU | 1875 unknowns")
set(skipped "the GPU comparison on a real adapter: skipped")
set(criterion "criterion 4 on a hardware adapter: passed on NVIDIA GeForce RTX 3060 (Vulkan), 2 comparisons")

# The verdict; the largest difference is a number's, not a text's, order.
expect(hardware hardware "" "${gpu} | 1.93e-11 | yes&${gpu} | 2.40e-12 | yes" passed
  "${criterion}, largest relative difference 1.93e-11" "MITCAD_FEA_REQUIRE_GPU=hardware (set by hand)")
expect(emulated 1 "" "${emulated} | 1.93e-11 | yes&${emulated} | 2.40e-12 | yes" passed
  "a check of the GPU code, not criterion 4 on a real adapter")
expect(mixed 1 "" "${gpu} | 1.93e-11 | yes&${emulated} | 2.40e-12 | yes" passed
  "not criterion 4 on a real adapter")
expect(over hardware "" "${gpu} | 1.93e-11 | yes&${gpu} | 2.00e-6 | NO" failed
  "1 of 2 comparisons over 1e-6, largest relative difference 2.00e-6")
expect(not_a_number hardware "" "${gpu} | NaN | NO&${gpu} | 2.40e-12 | yes" failed
  "1 of 2 comparisons over 1e-6")
expect(one_silent hardware "" "${gpu} | 1.93e-11 | yes&none" failed "recorded no comparison")
expect(silent hardware "" "none&none" failed "no comparison was recorded")
expect(off 0 "" "none&none" passed "${skipped} (MITCAD_FEA_REQUIRE_GPU=0")
# The crates named for the check script's fingerprint are those compared.
set(crates -DPACKAGE=mitcad-fea,mitcad-tetmesh)
expect(named hardware "" "${gpu} | 1.93e-11 | yes&${gpu} | 2.40e-12 | yes" passed "${criterion}")
set(crates -DPACKAGE=mitcad-fea)
expect(one_not_named hardware "" "${gpu} | 1.93e-11 | yes&${gpu} | 2.40e-12 | yes" failed
  "mitcad-tetmesh is compared but not named in PACKAGE")
unset(crates)

# What a Linux machine's files make of an unset variable.
if(CMAKE_HOST_UNIX AND NOT CMAKE_HOST_APPLE)
  set(both "${gpu} | 1.93e-11 | yes&${gpu} | 2.40e-12 | yes")
  set(software "${emulated} | 1.93e-11 | yes&${emulated} | 2.40e-12 | yes")
  set(lib usr/lib/x86_64-linux-gnu)
  set(icd usr/share/vulkan/icd.d)
  function(machine name)
    file(REMOVE_RECURSE "${WORK}/${name}")
    foreach(path IN LISTS ARGN)
      file(WRITE "${WORK}/${name}/${path}" "")
    endforeach()
  endfunction()
  function(manifest name file library)
    file(WRITE "${WORK}/${name}/${icd}/${file}" "{\"ICD\": {\"library_path\": \"${library}\"}}")
  endfunction()
  function(nvidia name module)
    manifest(${name} nvidia_icd.json libGLX_nvidia.so.0)
    file(CREATE_LINK libGLX_nvidia.so.580.196.07 "${WORK}/${name}/${lib}/libGLX_nvidia.so.0" SYMBOLIC)
    file(WRITE "${WORK}/${name}/proc/driver/nvidia/version"
      "NVRM version: NVIDIA UNIX x86_64 Kernel Module  ${module}  Wed Oct  7 19:57:28 UTC 2026\nGCC version:\n")
  endfunction()

  # No loader: skipped, also with a driver's manifest.
  machine(no_loader ${lib}/libvulkan_lvp.so)
  manifest(no_loader lvp_icd.json libvulkan_lvp.so)
  expect(no_loader "" "${WORK}/no_loader" "none&none" passed "${skipped}")
  # A manifest whose library is not there, and a hardware driver without a
  # device node (a cluster node, a container): skipped.
  machine(no_driver ${lib}/libvulkan.so.1 ${lib}/libvulkan_intel.so)
  manifest(no_driver lvp_icd.json libvulkan_lvp.so)
  manifest(no_driver intel_icd.json libvulkan_intel.so)
  expect(no_driver "" "${WORK}/no_driver" "none&none" passed "${skipped}")
  # Lavapipe: any adapter.
  machine(lavapipe ${lib}/libvulkan.so.1 ${lib}/libvulkan_lvp.so)
  manifest(lavapipe lvp_icd.json libvulkan_lvp.so)
  expect(lavapipe "" "${WORK}/lavapipe" "${software}" passed
    "Vulkan drivers lvp_icd.json" "MITCAD_FEA_REQUIRE_GPU=1" "not criterion 4 on a real adapter")
  # NVIDIA's driver with its device node: a hardware GPU.
  set(files ${lib}/libvulkan.so.1 ${lib}/libvulkan_lvp.so ${lib}/libGLX_nvidia.so.580.196.07
            dev/nvidia0 dev/dri/renderD128)
  machine(nvidia ${files})
  manifest(nvidia lvp_icd.json libvulkan_lvp.so)
  nvidia(nvidia 580.196.07)
  expect(nvidia "" "${WORK}/nvidia" "${both}" passed "MITCAD_FEA_REQUIRE_GPU=hardware"
    "NVIDIA kernel module and driver library 580.196.07" "${criterion}")
  # Its library updated and the machine not restarted: what is left.
  machine(updated ${files})
  manifest(updated lvp_icd.json libvulkan_lvp.so)
  nvidia(updated 580.178.04)
  expect(updated "" "${WORK}/updated" "${software}" passed "MITCAD_FEA_REQUIRE_GPU=1"
    "NVIDIA kernel module 580.178.04 but driver library 580.196.07" "not criterion 4 on a real adapter")
  # Hardware asked for by hand is not weakened by that.
  expect(updated_by_hand hardware "${WORK}/updated" "none&none" failed
    "MITCAD_FEA_REQUIRE_GPU=hardware (set by hand)")
endif()

if(NOT wrong STREQUAL "")
  message(FATAL_ERROR "the GPU check's rules: wrong: ${wrong}")
endif()
message("the GPU check's rules: passed")
