// SPDX-License-Identifier: MIT
//
// The kernel's approximations (GeomConvert_ApproxCurve and _ApproxSurface,
// Geom2dConvert_ApproxCurve, Approx_CurveOnSurface, …) keep a result that
// misses the tolerance they were asked for: HasResult() is then true, and
// for the curves IsDone() too. Whoever takes a result must ask its
// MaxError() (mitcad#7052: a surface left 0.05 mm off was used, and a curve
// was blamed). Of a surface whose own derivative jumps at a knot MaxError()
// does not tell the miss, so there it is measured too
// (detail::polynomial_surface).
//
//   test_approximation_errors DIR    scans DIR's .cpp files; prints each
//                                    finding as file:line and fails if any
//   test_approximation_errors --self-test
//                                    checks the scan on planted sources
//
// The scan reads the source text: where a line asks `name.HasResult()`, that
// line or one of the kReach lines after it asks `name.MaxError…()`.

#include <algorithm>
#include <cctype>
#include <cstddef>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#include "bundled_test.hpp"

namespace {

// Lines after a HasResult() within which the error is asked.
constexpr std::size_t kReach = 12;

std::vector<std::string> lines_of(const std::string& source) {
  std::vector<std::string> lines;
  std::istringstream in(source);
  for (std::string line; std::getline(in, line);) {
    // (A line comment asks nothing.)
    lines.push_back(line.substr(0, line.find("//")));
  }
  return lines;
}

bool in_name(char c) { return std::isalnum(static_cast<unsigned char>(c)) != 0 || c == '_'; }

// Whether the line asks `name.MaxError…`, of that name and no longer one.
bool asks_error(const std::string& line, const std::string& name) {
  const std::string call = name + ".MaxError";
  for (std::size_t at = line.find(call); at != std::string::npos; at = line.find(call, at + 1)) {
    if (at == 0 || !in_name(line[at - 1])) {
      return true;
    }
  }
  return false;
}

// The findings of one source, "file:line: name"; `asked` counts the places
// that ask for a result.
std::vector<std::string> scan(const std::string& file, const std::string& source, std::size_t& asked) {
  static const std::string call = ".HasResult()";
  const std::vector<std::string> lines = lines_of(source);
  std::vector<std::string> findings;
  for (std::size_t i = 0; i < lines.size(); ++i) {
    for (std::size_t at = lines[i].find(call); at != std::string::npos; at = lines[i].find(call, at + 1)) {
      std::size_t start = at;
      while (start > 0 && in_name(lines[i][start - 1])) {
        --start;
      }
      const std::string name = lines[i].substr(start, at - start);
      ++asked;
      bool measured = false;
      for (std::size_t j = i; j < std::min(lines.size(), i + kReach + 1) && !measured; ++j) {
        measured = asks_error(lines[j], name);
      }
      if (!measured) {
        findings.push_back(file + ":" + std::to_string(i + 1) + ": " + name);
      }
    }
  }
  return findings;
}

int self_test() {
  int failed = 0;
  const auto expect = [&failed](const std::string& source, std::size_t count) {
    std::size_t asked = 0;
    const std::size_t found = scan("planted.cpp", source, asked).size();
    if (found != count || asked == 0) {
      std::cerr << "self-test: " << found << " findings, expected " << count << " in: " << source << "\n";
      ++failed;
    }
  };
  expect("if (!approx.HasResult()) {\n  throw 1;\n}\nreturn approx.Curve();\n", 1);
  expect("if (approx.IsDone() && approx.HasResult()) {\n  return approx.Curve();\n}\n", 1);
  expect("if (approx.HasResult() && approx.MaxError() <= 1e-5) {\n  return approx.Curve();\n}\n", 0);
  expect("if (!approx.HasResult() ||\n    approx.MaxError3d() > 1e-5) {\n  throw 1;\n}\n", 0);
  // Another approximation's error, and one in a comment, do not count.
  expect("if (!approx.HasResult()) {\n  throw 1;\n}\nother_approx.MaxError();\n// approx.MaxError()\n", 1);
  if (failed == 0) {
    std::cout << "self-test passed\n";
  }
  return failed == 0 ? 0 : 1;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(approximation_errors) {
  if (argc != 2) {
    std::cerr << "usage: test_approximation_errors DIR | --self-test\n";
    return 2;
  }
  if (std::string(argv[1]) == "--self-test") {
    return self_test();
  }
  std::vector<std::string> findings;
  std::size_t asked = 0;
  for (const auto& entry : std::filesystem::directory_iterator(argv[1])) {
    if (entry.path().extension() != ".cpp") {
      continue;
    }
    std::ifstream in(entry.path(), std::ios::binary);
    std::stringstream text;
    text << in.rdbuf();
    for (std::string& finding : scan(entry.path().filename().string(), text.str(), asked)) {
      findings.push_back(std::move(finding));
    }
  }
  for (const std::string& finding : findings) {
    std::cout << finding << "\n";
  }
  if (!findings.empty()) {
    std::cout << findings.size()
              << " approximations are used without asking how far they lie off: compare MaxError() with the "
                 "tolerance the code needs\n";
    return 1;
  }
  std::cout << asked << " approximations, each asked its error\n";
  return asked == 0 ? 1 : 0;
}
