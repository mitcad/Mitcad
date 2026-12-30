// SPDX-License-Identifier: MIT
// AddressSanitizer's settings for MitCad, in every program of a build with
// MITCAD_ADDRESS_SANITIZER (cmake/AddressSanitizer.cmake, mitcad#7809; in no
// other build). ASAN_OPTIONS in the environment comes after them and wins.
//
// - detect_leaks=0: what Qt, OCCT and the graphics driver keep until the
//   process ends would be reported at every exit, and a program the build
//   itself runs (mitcad-translations) would fail the build with it.
// - use_sigaltstack=0: the crash handler (app/report/CrashHandler.cpp) has a
//   signal stack of its own, which the sanitizer would try to unmap.
// - detect_odr_violation=1: the shared core and a program over it may both
//   hold a variable of a header; only a different size is a fault.

extern "C" __attribute__((no_sanitize_address, used, visibility("default"))) const char* __asan_default_options();

extern "C" const char* __asan_default_options() {
  return "detect_leaks=0:use_sigaltstack=0:detect_odr_violation=1";
}
