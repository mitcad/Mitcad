// SPDX-License-Identifier: MIT
#pragma once

// Zips made in memory for the tests that read them through the bridge
// (browser_component_flow, ambientcg_zip): stored files, and a field of the
// directory changed afterwards, as in a damaged or hostile zip.

#include <cstdint>
#include <stdexcept>

#include <QByteArray>
#include <QList>
#include <QPair>
#include <QString>

namespace mitcad::storedzip {

inline std::uint32_t crc32(const QByteArray& data) {
  std::uint32_t crc = 0xFFFFFFFFu;
  for (const char byte : data) {
    crc ^= static_cast<std::uint8_t>(byte);
    for (int bit = 0; bit < 8; ++bit) {
      crc = (crc >> 1) ^ (0xEDB88320u & (0u - (crc & 1u)));
    }
  }
  return ~crc;
}

inline void put16(QByteArray& out, std::uint32_t value) {
  out.append(static_cast<char>(value & 0xFF));
  out.append(static_cast<char>((value >> 8) & 0xFF));
}

inline void put32(QByteArray& out, std::uint32_t value) {
  put16(out, value & 0xFFFF);
  put16(out, value >> 16);
}

// A zip of stored files, in the order given.
inline QByteArray zipOf(const QList<QPair<QString, QByteArray>>& files) {
  QByteArray zip;
  QByteArray directory;
  for (const auto& [name, data] : files) {
    const QByteArray path = name.toUtf8();
    const auto offset = static_cast<std::uint32_t>(zip.size());
    const std::uint32_t crc = crc32(data);
    const auto size = static_cast<std::uint32_t>(data.size());
    put32(zip, 0x04034b50);
    put16(zip, 20);
    put16(zip, 0x0800); // UTF-8 names
    put16(zip, 0);      // stored
    put16(zip, 0);
    put16(zip, 0x21);
    put32(zip, crc);
    put32(zip, size);
    put32(zip, size);
    put16(zip, static_cast<std::uint32_t>(path.size()));
    put16(zip, 0);
    zip.append(path);
    zip.append(data);
    put32(directory, 0x02014b50);
    put16(directory, 20);
    put16(directory, 20);
    put16(directory, 0x0800);
    put16(directory, 0);
    put16(directory, 0);
    put16(directory, 0x21);
    put32(directory, crc);
    put32(directory, size);
    put32(directory, size);
    put16(directory, static_cast<std::uint32_t>(path.size()));
    put16(directory, 0);
    put16(directory, 0);
    put16(directory, 0);
    put16(directory, 0);
    put32(directory, 0);
    put32(directory, offset);
    directory.append(path);
  }
  const auto directoryOffset = static_cast<std::uint32_t>(zip.size());
  zip.append(directory);
  put32(zip, 0x06054b50);
  put16(zip, 0);
  put16(zip, 0);
  put16(zip, static_cast<std::uint32_t>(files.size()));
  put16(zip, static_cast<std::uint32_t>(files.size()));
  put32(zip, static_cast<std::uint32_t>(directory.size()));
  put32(zip, directoryOffset);
  put16(zip, 0);
  return zip;
}

// `zip` (zipOf's) with the 32-bit field at `offset` of the directory's
// record of `name` set to `value`: 16 is the checksum, 24 the size. Throws
// when the zip has no such file: the test is wrong then.
inline QByteArray withDirectoryField(QByteArray zip, const QString& name, qsizetype offset, std::uint32_t value) {
  constexpr qsizetype kRecord = 46; // the record's bytes before the name
  const qsizetype at = zip.lastIndexOf(name.toUtf8());
  if (at < kRecord) {
    throw std::invalid_argument("the zip has no file of that name");
  }
  QByteArray field;
  put32(field, value);
  zip.replace(at - kRecord + offset, field.size(), field);
  return zip;
}

} // namespace mitcad::storedzip
