# SPDX-License-Identifier: MIT
# The release gate of the render worker's GPU devices (mitcad#7165,
# cmake/RenderDevices.cmake), on made-up device, kernel and library lists: a
# release configure needs exactly the devices that it names
# (MITCAD_RENDER_REQUIRED_DEVICES, CPU;CUDA in the release builds) with their
# kernels and runtime, and stops on a prefix that lost one of them; a
# development configure takes any prefix.
#
#   cmake -P tools/render-devices-gate-test.cmake
#
# The ctest repo.render_devices_gate.

# The project's policies (if(... IN_LIST ...) among them) in script mode.
cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/../cmake/RenderDevices.cmake")

set(failures 0)
# expect(description, devices, kernels, oneapi, required, reason): the reason
# to stop; empty when the configure goes on.
function(expect description devices kernels oneapi required reason)
  mitcad_render_devices_problem("${devices}" "${kernels}" "${oneapi}" "${required}" problem)
  if(problem STREQUAL reason)
    message("ok   ${description}: '${problem}'")
  else()
    message("FAIL: ${description}: '${problem}', not '${reason}'")
    math(EXPR failures "${failures} + 1")
  endif()
  set(failures ${failures} PARENT_SCOPE)
endfunction()

set(all "CPU;CUDA;HIP;ONEAPI")
set(lib "/prefix/install/cycles/kernels/lib")
set(cuda "${lib}/kernel_sm_75.cubin.zst;${lib}/kernel_compute_75.ptx.zst")
set(hip "${lib}/kernel_gfx1030.fatbin.zst;${lib}/kernel_gfx90c.fatbin.zst")
set(dir "/prefix/install/cycles/oneapi")
set(linux "${dir}/libcycles_kernel_oneapi_jit.so;${dir}/libsycl.so.8;${dir}/libumf.so.1"
          "${dir}/libur_adapter_level_zero.so.0;${dir}/libur_adapter_level_zero_v2.so.0;${dir}/libur_loader.so.0")
set(windows "C:${dir}/cycles_kernel_oneapi_jit.dll;C:${dir}/sycl8.dll;C:${dir}/ur_adapter_level_zero.dll"
            "C:${dir}/ur_loader.dll;C:${dir}/ur_win_proxy_loader.dll")

# The release builds' CPU;CUDA: a prefix of --cuda alone does, a full one too.
expect("a release on a prefix of --cuda alone" "CPU;CUDA" "${cuda}" "" "CPU;CUDA" "")
expect("a release on a full prefix" "${all}" "${cuda};${hip}" "${linux}" "CPU;CUDA" "")
expect("a release on a prefix for the CPU" "CPU" "" "" "CPU;CUDA" "has the devices CPU, without CUDA")
expect("a release without CUDA" "CPU;HIP;ONEAPI" "${hip}" "${linux}" "CPU;CUDA"
       "has the devices CPU, HIP, ONEAPI, without CUDA")
expect("a release that lost the CUDA kernels" "CPU;CUDA" "" "" "CPU;CUDA" "has no CUDA kernels")
expect("a release with HIP's kernels only" "${all}" "${hip}" "${linux}" "CPU;CUDA" "has no CUDA kernels")
# HIP and oneAPI, when a configure names them.
expect("everything named, on Linux" "${all}" "${cuda};${hip}" "${linux}" "${all}" "")
expect("everything named, on Windows" "${all}" "${cuda};${hip}" "${windows}" "${all}" "")
expect("HIP named, --cuda alone" "CPU;CUDA" "${cuda}" "" "${all}" "has the devices CPU, CUDA, without HIP")
expect("oneAPI named, without it" "CPU;CUDA;HIP" "${cuda};${hip}" "" "${all}"
       "has the devices CPU, CUDA, HIP, without ONEAPI")
expect("HIP named, its kernels lost" "${all}" "${cuda}" "${linux}" "${all}" "has no HIP kernels")
expect("oneAPI named, its libraries lost" "${all}" "${cuda};${hip}" "" "${all}"
       "has no cycles_kernel_oneapi library for oneAPI")
set(no_adapters ${linux})
list(FILTER no_adapters EXCLUDE REGEX "adapter")
expect("oneAPI named, the Level Zero adapters lost" "${all}" "${cuda};${hip}" "${no_adapters}" "${all}"
       "has no ur_adapter_level_zero library for oneAPI")
expect("a CPU-only release check" "CPU" "" "" "CPU" "")
expect("a development build with CUDA alone" "CPU;CUDA" "${cuda}" "" "" "")
expect("a development build for the CPU" "CPU" "" "" "" "")

if(failures GREATER 0)
  message(FATAL_ERROR "${failures} checks of the render devices' gate failed")
endif()
message("PASS: a release's render prefix is checked for the devices it names")
