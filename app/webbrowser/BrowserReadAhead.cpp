// SPDX-License-Identifier: MIT
// The browser engine's files read ahead (mitcad#7276): see
// BrowserReadAhead.hpp.
#include "BrowserReadAhead.hpp"

#include <algorithm>

#include <QtEndian>

#ifdef Q_OS_LINUX
#include <fcntl.h>

#include <QDebug>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QThreadPool>
#endif

namespace mitcad::browserreadahead {
namespace {

// The ELF format's own numbers (elf.h, which only Linux has).
constexpr qsizetype kFileHeaderSize = 64;
constexpr qsizetype kProgramHeaderSize = 56;
constexpr quint32 kLoadedSegment = 1; // PT_LOAD

template <typename Number>
Number numberAt(const QByteArray& bytes, qsizetype offset) {
  return qFromLittleEndian<Number>(bytes.constData() + offset);
}

} // namespace

std::vector<Range> mappedRanges(const QByteArray& head, qint64 fileSize) {
  // The magic number, 64-bit, little-endian.
  if (head.size() < kFileHeaderSize || !head.startsWith("\x7f" "ELF\x02\x01")) {
    return {};
  }
  const quint64 table = numberAt<quint64>(head, 32);
  const qsizetype entrySize = numberAt<quint16>(head, 54);
  const qsizetype entries = numberAt<quint16>(head, 56);
  if (entrySize < kProgramHeaderSize || table > static_cast<quint64>(head.size()) ||
      entries * entrySize > head.size() - static_cast<qsizetype>(table)) {
    return {};
  }
  std::vector<Range> ranges;
  const quint64 end = static_cast<quint64>(std::max<qint64>(fileSize, 0));
  for (qsizetype entry = 0; entry < entries; ++entry) {
    const qsizetype at = static_cast<qsizetype>(table) + entry * entrySize;
    if (numberAt<quint32>(head, at) != kLoadedSegment) {
      continue;
    }
    const quint64 offset = numberAt<quint64>(head, at + 8);
    const quint64 size = numberAt<quint64>(head, at + 32);
    if (offset > end || size > end - offset) {
      return {};
    }
    if (size > 0) {
      ranges.push_back(Range{static_cast<qint64>(offset), static_cast<qint64>(size)});
    }
  }
  std::sort(ranges.begin(), ranges.end(), [](const Range& a, const Range& b) { return a.offset < b.offset; });
  return ranges;
}

#ifdef Q_OS_LINUX
namespace {

// The kernel cuts one request to its read-ahead window, 128 KiB by default,
// so a longer one would leave out the rest of itself.
constexpr qint64 kRequest = 128 * 1024;
// The program headers follow the file header.
constexpr qint64 kHead = 4096;

// The bytes of `path` asked for: an ELF library's mapped parts, any other
// file as a whole.
qint64 readFileAhead(const QString& path) {
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly | QIODevice::Unbuffered)) {
    return 0;
  }
  const QByteArray head = file.read(kHead);
  std::vector<Range> ranges = mappedRanges(head, file.size());
  if (ranges.empty() && !head.startsWith("\x7f" "ELF")) {
    ranges.push_back(Range{0, file.size()});
  }
  qint64 asked = 0;
  for (const Range& range : ranges) {
    const qint64 end = range.offset + range.size;
    for (qint64 at = range.offset; at < end; at += kRequest) {
      const qint64 size = std::min(kRequest, end - at);
      if (posix_fadvise(file.handle(), static_cast<off_t>(at), static_cast<off_t>(size), POSIX_FADV_WILLNEED) != 0) {
        return asked;
      }
      asked += size;
    }
  }
  return asked;
}

} // namespace

void start(const QString& folder) {
  QThreadPool::globalInstance()->start([folder] {
    QElapsedTimer clock;
    clock.start();
    qint64 asked = 0;
    // What every start of the engine reads, in the order it does.
    for (const char* const name : {"libcef.so", "icudtl.dat", "v8_context_snapshot.bin", "resources.pak"}) {
      asked += readFileAhead(QDir(folder).filePath(QLatin1String(name)));
    }
    qInfo().noquote() << QStringLiteral("Component browser: the engine's files read ahead, %1 MB asked for in %2 ms")
                             .arg(asked / 1000000)
                             .arg(clock.elapsed());
  });
}
#else
void start(const QString& folder) { Q_UNUSED(folder) }
#endif

} // namespace mitcad::browserreadahead
