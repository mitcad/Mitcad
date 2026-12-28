// SPDX-License-Identifier: MIT
#pragma once

// The browser engine's files read ahead on Linux (mitcad#7276). The loader
// maps CEF's library, over a gigabyte with its debug information, and its
// pages then come in one fault at a time as they are touched: first 27 MB of
// relocations, then code all over the file. From a cold disk or a network
// folder each fault waits for its own small read, and opening the browser
// took ten seconds with next to no processor time. Asked for in order and
// ahead, the same pages come at the disk's full speed, and only those the
// loader maps: a quarter of the file. Pages already in memory cost nothing.

#include <vector>

#include <QByteArray>
#include <QString>
#include <QtGlobal>

namespace mitcad::browserreadahead {

struct Range {
  qint64 offset = 0;
  qint64 size = 0;
};

// The parts of a 64-bit little-endian ELF file of `fileSize` bytes that its
// loader maps (its PT_LOAD segments), in the file's order; `head` is the
// file's beginning with its program headers. Empty for any other file and
// for one whose headers do not fit in `head` or name bytes past its end.
std::vector<Range> mappedRanges(const QByteArray& head, qint64 fileSize);

// Starts reading the engine's files in the component's `folder` ahead on a
// thread of its own and returns at once; on Linux only (nothing elsewhere).
// The files are only read, and a file that does not open is left to the
// loader, which says what is wrong with it.
void start(const QString& folder);

} // namespace mitcad::browserreadahead
