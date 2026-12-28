# SPDX-License-Identifier: MIT
# The GPU against the CPU on a real adapter (mitcad#3882; criterion 4 of
# mitcad#1335 section 15), the ctest core.fea_gpu:
#
#   cmake -DLIST=<file> -DRUNNER=<core/cargo-tests.cmake> [-DRECORD=<file>]
#         [-DPACKAGE=<crate>,<crate>] [-DROOT=<folder>] -P gpu-check.cmake
#
# (ROOT stands before the system's paths looked at below; only the rules'
# own test, core.fea_gpu_rules in gpu-check-test.cmake, gives it.)
#
# PACKAGE names the crates whose tests run here. The check script reads it in
# the ctest's command to know which crates' changes run the test again
# (tools/ctest-fingerprints.py, mitcad#7063), so a crate compared here that a
# given PACKAGE leaves out fails the check.
#
# core.fea's gpu_backend tests and core.tetmesh's comparison on the phase 1
# cases run with MITCAD_FEA_REQUIRE_GPU set, so a machine that has an
# adapter fails them when the backend loses it instead of skipping, and
# their output (the adapter with its graphics interface, each case's
# largest relative difference) stays in the log. The rules of the
# requirement are mitcad_fea::test_gpu's (core/fea/src/test_gpu.rs):
#
#   unset or empty  found here (below), or skipped
#   1 (any value)   any adapter, one emulated on the CPU (Mesa's lavapipe,
#                   Windows' WARP) counting: a check of the GPU code
#   hardware        a hardware GPU (discrete or integrated); an emulated or
#                   virtual adapter fails: criterion 4 on a real adapter
#   0               skipped on purpose, which the test says
#
# A GPU that is there but cannot be used (its device refused, its kernels
# not compiling) fails the comparisons whatever the requirement, also when
# a software adapter could take its place. So does a solution with a value
# that is not a number, and a crate whose comparisons record nothing.
#
# The record (mitcad#5694): each comparison appends its row to RECORD (by
# default fea-gpu-record.md in the test's folder, the core build folder):
# a Markdown table of the comparison, the adapter with its graphics
# interface, the adapter's type, the system's size, the largest relative
# difference and whether it is within 1e-6, under a head naming the
# machine, the requirement and WGPU_BACKEND, and above the verdict: either
# "criterion 4 on a hardware adapter: passed" with the adapters and the
# largest difference, or that the comparisons ran on an emulated or virtual
# adapter only, which is a check of the GPU code and not criterion 4 on a
# real adapter. The file is written anew at each run; the log shows it too,
# for the ticket.
#
# core.flow_gpu asks the same of a machine for the airflow solver's
# comparison (mitcad#6076), with -DTEST_NAME=<ctest>, one crate as PACKAGE
# and -DFILTER=<tests>: it steps in single precision, so it has a limit of
# its own in its test, and neither the record nor criterion 4.
#
# The variable is set by hand, or found here (mitcad#5694): on Linux, the
# Vulkan loader (libvulkan.so.1) with a Vulkan driver that has something
# to run on, either Mesa's lavapipe (a Vulkan device on the CPU, which
# needs no hardware) or a hardware driver with a GPU device node
# (/dev/dri/renderD*, /dev/nvidia0). A driver's manifest is looked for
# where the loader looks (VK_DRIVER_FILES, VK_ICD_FILENAMES, the icd.d
# folders), and a manifest counts only when its library is there (an
# absolute path, or a name in the library folders). Such a machine runs
# the comparisons on every check, so a regression fails there. NVIDIA's
# driver with its device node (/dev/nvidia0, the kernel module loaded)
# makes the requirement `hardware`: that machine is meant to compute on its
# GPU, and a run that falls back to lavapipe there fails instead of being
# counted; the log names the kernel module's and the driver library's
# versions, which must match for the adapter to open. Where they differ (a
# driver updated and the machine not yet restarted) that driver is not
# counted: the machine's state is no fault of the GPU code, so the
# comparisons run on what is left (1, lavapipe) and the log and the record
# say why the hardware was not used. Other device nodes (/dev/dri/renderD*)
# make it 1: Mesa installs the manifests of every vendor's driver, so a
# node does not tell which of them has hardware.
#
# In a run with cluster nodes the test keeps to the machine of the run (its
# label here-only, tools/testrun/README.md): the nodes' root has no Vulkan
# driver, so placed there it would be skipped although the machine of the
# run has an adapter.
#
# Elsewhere the test says plainly that it is skipped (ctest's
# SKIP_REGULAR_EXPRESSION), and why: a Linux machine without the loader or
# a driver (also the Ubuntu 24.04 build root, tools/dev-env/build-root.sh,
# whose /dev holds no GPU's node: only a lavapipe installed in it counts
# there), and Windows and macOS unless the variable is set, because their adapters cannot be told
# from outside the process (Windows always lists its software adapter, a
# macOS virtual machine may have no Metal device); criterion 4 there is
# run by hand with MITCAD_FEA_REQUIRE_GPU=hardware and recorded in
# mitcad#3882. core.fea and core.tetmesh still run the same comparisons
# wherever an adapter happens to be there.
cmake_minimum_required(VERSION 3.24)

if(NOT DEFINED ROOT)
  set(ROOT "")
endif()
set(library_dirs /usr/lib/x86_64-linux-gnu /usr/lib/aarch64-linux-gnu /usr/lib64 /usr/lib
                 /lib/x86_64-linux-gnu /lib/aarch64-linux-gnu /lib64 /lib /usr/local/lib)
list(TRANSFORM library_dirs PREPEND "${ROOT}")

# The library `name` (a file name the loader looks up) in the library
# folders, in `out`, or empty.
function(find_library_file out name)
  set(${out} "" PARENT_SCOPE)
  foreach(dir IN LISTS library_dirs)
    if(EXISTS "${dir}/${name}")
      set(${out} "${dir}/${name}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
endfunction()

# The Vulkan drivers of a Linux machine that have something to run on, in
# `out` (their manifests' file names), or empty; `out_nvidia` is ON when
# one of them is NVIDIA's driver with its device node. With
# `nvidia_matches` OFF (its kernel module and library differ) that driver
# is left out.
function(vulkan_driver out out_nvidia nvidia_matches)
  set(${out} "" PARENT_SCOPE)
  set(${out_nvidia} OFF PARENT_SCOPE)
  find_library_file(loader libvulkan.so.1)
  if(loader STREQUAL "")
    return()
  endif()
  set(manifests "")
  foreach(variable VK_DRIVER_FILES VK_ICD_FILENAMES)
    if(NOT "$ENV{${variable}}" STREQUAL "")
      string(REPLACE ":" ";" listed "$ENV{${variable}}")
      list(APPEND manifests ${listed})
    endif()
  endforeach()
  if(manifests STREQUAL "")
    foreach(dir /etc/vulkan/icd.d /usr/local/share/vulkan/icd.d /usr/share/vulkan/icd.d)
      file(GLOB found "${ROOT}${dir}/*.json")
      list(APPEND manifests ${found})
    endforeach()
  endif()
  file(GLOB render_nodes "${ROOT}/dev/dri/renderD*")
  set(nvidia_node OFF)
  if(EXISTS "${ROOT}/dev/nvidia0")
    set(nvidia_node ON)
  endif()
  set(usable "")
  set(nvidia OFF)
  foreach(manifest IN LISTS manifests)
    if(NOT EXISTS "${manifest}" OR IS_DIRECTORY "${manifest}")
      continue()
    endif()
    file(READ "${manifest}" text)
    string(JSON library ERROR_VARIABLE invalid GET "${text}" ICD library_path)
    if(invalid)
      continue()
    endif()
    if(IS_ABSOLUTE "${library}")
      if(NOT EXISTS "${ROOT}${library}")
        continue()
      endif()
    elseif(NOT library MATCHES "/")
      find_library_file(found "${library}")
      if(found STREQUAL "")
        continue()
      endif()
    endif()
    get_filename_component(name "${manifest}" NAME)
    string(TOLOWER "${name} ${library}" lowered)
    if(lowered MATCHES "nvidia")
      if(nvidia_node AND nvidia_matches)
        set(nvidia ON)
        list(APPEND usable "${name}")
      endif()
    elseif(lowered MATCHES "lvp_icd|libvulkan_lvp" OR render_nodes)
      list(APPEND usable "${name}")
    endif()
  endforeach()
  list(JOIN usable ", " usable)
  set(${out} "${usable}" PARENT_SCOPE)
  set(${out_nvidia} ${nvidia} PARENT_SCOPE)
endfunction()

# NVIDIA's kernel module and driver library versions, in `out` (a
# sentence), or empty when the machine has no NVIDIA driver; `out_matches`
# is OFF when both are read and differ.
function(nvidia_versions out out_matches)
  set(${out} "" PARENT_SCOPE)
  set(${out_matches} ON PARENT_SCOPE)
  if(NOT EXISTS "${ROOT}/proc/driver/nvidia/version")
    return()
  endif()
  file(STRINGS "${ROOT}/proc/driver/nvidia/version" lines LIMIT_COUNT 1)
  string(REGEX MATCH "[0-9]+\\.[0-9]+(\\.[0-9]+)?" module "${lines}")
  set(library "")
  find_library_file(found libGLX_nvidia.so.0)
  if(NOT found STREQUAL "")
    file(REAL_PATH "${found}" real)
    string(REGEX MATCH "[0-9]+\\.[0-9]+(\\.[0-9]+)?$" library "${real}")
  endif()
  if(module STREQUAL "" OR library STREQUAL "")
    set(${out} "NVIDIA kernel module ${module}, driver library ${library} (one of them not read)" PARENT_SCOPE)
  elseif(module STREQUAL library)
    set(${out} "NVIDIA kernel module and driver library ${module}" PARENT_SCOPE)
  else()
    set(${out} "NVIDIA kernel module ${module} but driver library ${library}: they must match for the adapter to open (restart after a driver update, or install the module's driver)" PARENT_SCOPE)
    set(${out_matches} OFF PARENT_SCOPE)
  endif()
endfunction()

set(requirement "$ENV{MITCAD_FEA_REQUIRE_GPU}")
string(STRIP "${requirement}" requirement)
set(how "set by hand")
set(nvidia_note "")
set(nvidia_matches ON)
if(CMAKE_HOST_UNIX AND NOT CMAKE_HOST_APPLE AND NOT requirement STREQUAL "0")
  nvidia_versions(nvidia_note nvidia_matches)
  if(NOT nvidia_note STREQUAL "")
    message("the GPU comparison on a real adapter: ${nvidia_note}")
  endif()
endif()
if(requirement STREQUAL "0")
  message("the GPU comparison on a real adapter: skipped (MITCAD_FEA_REQUIRE_GPU=0 skips it on purpose)")
  return()
elseif(requirement STREQUAL "")
  if(CMAKE_HOST_UNIX AND NOT CMAKE_HOST_APPLE)
    vulkan_driver(driver nvidia ${nvidia_matches})
    if(driver STREQUAL "")
      message("the GPU comparison on a real adapter: skipped (MITCAD_FEA_REQUIRE_GPU is not set and this machine has no Vulkan loader with a driver to run on)")
      return()
    endif()
    if(nvidia)
      set(requirement hardware)
      set(how "found: Vulkan drivers ${driver}; NVIDIA's driver with its device node, so a hardware GPU is required")
    else()
      set(requirement 1)
      set(how "found: Vulkan drivers ${driver}")
    endif()
    message("the GPU comparison on a real adapter: ${how}, MITCAD_FEA_REQUIRE_GPU=${requirement}")
  else()
    message("the GPU comparison on a real adapter: skipped (MITCAD_FEA_REQUIRE_GPU is not set; outside Linux the adapter is not looked for: set it to hardware to run criterion 4)")
    return()
  endif()
endif()
set(ENV{MITCAD_FEA_REQUIRE_GPU} "${requirement}")

if(DEFINED FILTER)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" "-DLIST=${LIST}" "-DTEST_NAME=${TEST_NAME}" -P "${RUNNER}"
            -- run ${PACKAGE} ${FILTER} --nocapture --test-threads=1
    RESULT_VARIABLE result)
  if(NOT result EQUAL 0)
    message(FATAL_ERROR "the GPU comparison failed: ${PACKAGE}, ${FILTER}")
  endif()
  message("the GPU comparison on a real adapter: passed (MITCAD_FEA_REQUIRE_GPU=${requirement})")
  return()
endif()

# The record's head and the table's header (mitcad_fea::test_gpu's
# RECORD_HEADER); the comparisons append the rows.
if(NOT DEFINED RECORD OR RECORD STREQUAL "")
  set(RECORD "${CMAKE_CURRENT_BINARY_DIR}/fea-gpu-record.md")
endif()
set(ENV{MITCAD_FEA_GPU_RECORD} "${RECORD}")
cmake_host_system_information(RESULT os_name QUERY OS_NAME)
cmake_host_system_information(RESULT os_release QUERY OS_RELEASE)
cmake_host_system_information(RESULT processor QUERY PROCESSOR_DESCRIPTION)
string(TIMESTAMP when "%Y-%m-%d %H:%M UTC" UTC)
if("$ENV{WGPU_BACKEND}" STREQUAL "")
  set(interface "WGPU_BACKEND not set: the best adapter of Vulkan, Metal or DX12")
else()
  set(interface "WGPU_BACKEND=$ENV{WGPU_BACKEND}")
endif()
set(head "# The GPU comparison on a real adapter (criterion 4)\n\n")
string(APPEND head "- when: ${when}\n")
string(APPEND head "- machine: ${os_name} ${os_release}, ${processor}\n")
string(APPEND head "- requirement: MITCAD_FEA_REQUIRE_GPU=${requirement} (${how})\n")
string(APPEND head "- graphics interface: ${interface}\n")
if(NOT nvidia_note STREQUAL "")
  string(APPEND head "- ${nvidia_note}\n")
endif()
string(APPEND head "\n| comparison | adapter | adapter type | size | largest relative difference | within 1e-6 |\n|---|---|---|---|---|---|\n")
file(WRITE "${RECORD}" "${head}")

set(failed "")
# The record's rows so far, in `out`.
function(count_rows out)
  file(STRINGS "${RECORD}" rows REGEX "^\\| ")
  list(LENGTH rows count)
  set(${out} ${count} PARENT_SCOPE)
endfunction()
string(REPLACE "," ";" named "${PACKAGE}")
function(compare package filter)
  if(DEFINED PACKAGE AND NOT package IN_LIST named)
    set(failed "${failed}${package} is compared but not named in PACKAGE; " PARENT_SCOPE)
    return()
  endif()
  count_rows(before)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" "-DLIST=${LIST}" "-DTEST_NAME=core.fea_gpu" -P "${RUNNER}"
            -- run ${package} ${filter} --nocapture --test-threads=1
    RESULT_VARIABLE result)
  count_rows(after)
  if(NOT result EQUAL 0)
    set(failed "${failed}${package} ${filter}; " PARENT_SCOPE)
  elseif(after EQUAL before)
    set(failed "${failed}${package} ${filter} recorded no comparison; " PARENT_SCOPE)
  endif()
endfunction()

compare(mitcad-fea gpu_backend::)
compare(mitcad-tetmesh gpu_backend_matches_the_cpu_on_the_phase_1_cases)

# The verdict from the rows: the adapters and their types, the largest
# difference, the rows over the limit.
file(STRINGS "${RECORD}" lines)
set(rows 0)
set(over 0)
set(largest "")
set(adapters "")
set(types "")
foreach(line IN LISTS lines)
  if(NOT line MATCHES "^\\| " OR line MATCHES "^\\| comparison \\|")
    continue()
  endif()
  string(REPLACE "|" ";" cells "${line}")
  list(GET cells 2 adapter)
  list(GET cells 3 type)
  list(GET cells 5 difference)
  list(GET cells 6 within)
  string(STRIP "${adapter}" adapter)
  string(STRIP "${type}" type)
  string(STRIP "${difference}" difference)
  string(STRIP "${within}" within)
  math(EXPR rows "${rows} + 1")
  list(APPEND adapters "${adapter}")
  list(APPEND types "${type}")
  if(NOT within STREQUAL "yes")
    math(EXPR over "${over} + 1")
  endif()
  if(difference MATCHES "^[0-9]" AND (largest STREQUAL "" OR difference GREATER largest))
    set(largest "${difference}")
  endif()
endforeach()
list(REMOVE_DUPLICATES adapters)
list(REMOVE_DUPLICATES types)
list(JOIN adapters ", " adapters)
if(over GREATER 0)
  set(failed "${failed}over the limit; ")
endif()
if(rows EQUAL 0)
  set(verdict "FAILED: no comparison was recorded")
elseif(NOT failed STREQUAL "")
  set(verdict "FAILED on ${adapters}: ${over} of ${rows} comparisons over 1e-6, largest relative difference ${largest}")
elseif(types STREQUAL "hardware GPU")
  set(verdict "criterion 4 on a hardware adapter: passed on ${adapters}, ${rows} comparisons, largest relative difference ${largest} (limit 1e-6)")
else()
  list(JOIN types ", " types)
  set(verdict "the comparisons passed on ${adapters} (${types}), largest relative difference ${largest}: a check of the GPU code, not criterion 4 on a real adapter (MITCAD_FEA_REQUIRE_GPU=hardware requires one)")
endif()
file(APPEND "${RECORD}" "\nResult: ${verdict}\n")
file(READ "${RECORD}" record)
message("the GPU comparison's record (${RECORD}):\n\n${record}")
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "the GPU comparison failed: ${failed}${verdict}")
endif()
message("the GPU comparison on a real adapter: passed (${verdict})")
