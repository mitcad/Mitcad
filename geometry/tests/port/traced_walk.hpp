// SPDX-License-Identifier: MIT
#pragma once

// What a fillet's walk says on the standard error while it is traced
// (MITCAD_TRACE_FILLET_WALK, port patch 2141), for the port tests that count
// its steps instead of its seconds.

#include <chrono>
#include <cstddef>
#include <cstdio>
#include <filesystem>
#include <functional>
#include <string>
#include <system_error>

#ifdef _WIN32
#include <io.h>
#include <stdlib.h>
#else
#include <stdlib.h>
#include <unistd.h>
#endif

namespace port {

inline void set_environment(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  if (value[0] == '\0') {
    unsetenv(name);
  } else {
    setenv(name, value, 1);
  }
#endif
}

// What `run` writes on the standard error with the fillet walk traced: the
// standard error sent to a file of its own meanwhile and read back.
inline std::string traced_walk(const std::function<void()>& run) {
  std::error_code       error;
  const auto            stamp = std::chrono::steady_clock::now().time_since_epoch().count();
  std::filesystem::path path  = std::filesystem::temp_directory_path(error);
  if (error) {
    path = std::filesystem::current_path();
  }
  path /= "mitcad-port-trace-" + std::to_string(static_cast<long long>(stamp)) + ".txt";
  std::FILE* file = nullptr;
#ifdef _MSC_VER
  if (fopen_s(&file, path.string().c_str(), "w+") != 0) {
    file = nullptr;
  }
#else
  file = std::fopen(path.string().c_str(), "w+");
#endif
  if (file == nullptr) {
    std::fprintf(stderr, "traced_walk: cannot open %s\n", path.string().c_str());
    return std::string();
  }
  std::fflush(stderr);
#ifdef _WIN32
  const int  saved      = _dup(_fileno(stderr));
  const bool redirected = saved >= 0 && _dup2(_fileno(file), _fileno(stderr)) == 0;
#else
  const int  saved      = dup(fileno(stderr));
  const bool redirected = saved >= 0 && dup2(fileno(file), fileno(stderr)) >= 0;
#endif
  set_environment("MITCAD_TRACE_FILLET_WALK", "1");
  run();
  set_environment("MITCAD_TRACE_FILLET_WALK", "");
  std::fflush(stderr);
  if (saved >= 0) {
#ifdef _WIN32
    _dup2(saved, _fileno(stderr));
    _close(saved);
#else
    if (dup2(saved, fileno(stderr)) < 0) {
      std::fputs("traced_walk: the standard error not restored\n", stdout);
    }
    close(saved);
#endif
  }
  std::string text;
  if (redirected) {
    std::rewind(file);
    char buffer[4096];
    for (std::size_t got = 0; (got = std::fread(buffer, 1, sizeof buffer, file)) > 0;) {
      text.append(buffer, got);
    }
  }
  std::fclose(file);
  std::filesystem::remove(path, error);
  return text;
}

// How many times `text` has `what`.
inline int times_in(const std::string& text, const std::string& what) {
  int count = 0;
  for (std::size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + what.size())) {
    ++count;
  }
  return count;
}

} // namespace port
