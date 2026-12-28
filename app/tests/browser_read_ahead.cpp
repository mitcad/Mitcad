// SPDX-License-Identifier: MIT
// Which parts of the browser engine's library are read ahead (mitcad#7276,
// webbrowser/BrowserReadAhead.hpp): the segments the loader maps, in the
// file's order, never the debug information after them; nothing of a file
// that is no 64-bit little-endian ELF file, is cut short, or names bytes
// past its end.
#include "UnitTests.hpp"
#include "webbrowser/BrowserReadAhead.hpp"

#include <cstdio>
#include <vector>

#include <QByteArray>
#include <QtEndian>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_read_ahead.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expression) check((expression), #expression, __LINE__)

using mitcad::browserreadahead::mappedRanges;
using mitcad::browserreadahead::Range;

struct Segment {
  quint32 type;
  quint64 offset;
  quint64 size;
};

template <typename Number>
void put(QByteArray& bytes, qsizetype offset, Number value) {
  qToLittleEndian<Number>(value, bytes.data() + offset);
}

// The beginning of a library with these segments.
QByteArray library(const std::vector<Segment>& segments) {
  QByteArray head(4096, '\0');
  head.replace(0, 6, QByteArray("\x7f" "ELF\x02\x01", 6));
  put<quint64>(head, 32, 64);
  put<quint16>(head, 54, 56);
  put<quint16>(head, 56, static_cast<quint16>(segments.size()));
  qsizetype at = 64;
  for (const Segment& segment : segments) {
    put<quint32>(head, at, segment.type);
    put<quint64>(head, at + 8, segment.offset);
    put<quint64>(head, at + 32, segment.size);
    at += 56;
  }
  return head;
}

bool same(const std::vector<Range>& ranges, const std::vector<Range>& expected) {
  if (ranges.size() != expected.size()) {
    return false;
  }
  for (std::size_t i = 0; i < ranges.size(); ++i) {
    if (ranges[i].offset != expected[i].offset || ranges[i].size != expected[i].size) {
      return false;
    }
  }
  return true;
}

} // namespace

int browserReadAheadTests() {
  // The mapped parts of a file of 1000000 bytes whose rest is debug
  // information; the other kinds of segment (here dynamic linking's, 2) and
  // one with nothing in the file are left out.
  const std::vector<Segment> segments = {{1, 300000, 5000}, {1, 0, 200000}, {2, 300100, 64}, {1, 305000, 0}};
  CHECK(same(mappedRanges(library(segments), 1000000), {{0, 200000}, {300000, 5000}}));
  // To the file's last byte, and one past it.
  CHECK(same(mappedRanges(library({{1, 1000, 500}}), 1500), {{1000, 500}}));
  CHECK(mappedRanges(library({{1, 1000, 501}}), 1500).empty());
  CHECK(mappedRanges(library({{1, ~quint64{0}, 2}}), 1500).empty());
  // The headers cut short, or outside what was read.
  CHECK(mappedRanges(library(segments).left(200), 1000000).empty());
  CHECK(mappedRanges(library(segments).left(20), 1000000).empty());
  QByteArray outside = library(segments);
  put<quint64>(outside, 32, ~quint64{0});
  CHECK(mappedRanges(outside, 1000000).empty());
  // Other files: data, a 32-bit library, a big-endian one.
  CHECK(mappedRanges(QByteArray(4096, 'x'), 1000000).empty());
  QByteArray narrow = library(segments);
  narrow[4] = '\x01';
  CHECK(mappedRanges(narrow, 1000000).empty());
  QByteArray big = library(segments);
  big[5] = '\x02';
  CHECK(mappedRanges(big, 1000000).empty());
  CHECK(mappedRanges(QByteArray(), 0).empty());
  return failures;
}
MITCAD_UNIT_TEST(browserReadAheadTests);
