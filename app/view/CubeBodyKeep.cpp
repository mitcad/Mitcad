// SPDX-License-Identifier: MIT
#include "CubeBodyKeep.hpp"

#include <cmath>
#include <utility>

#include <QCoreApplication>
#include <QDataStream>
#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIODevice>
#include <QSaveFile>
#include <QStandardPaths>
#include <QTimer>
#include <QtGlobal>

namespace mitcad {

namespace {

// "MCOB" and the format's version. Another version reads as no body.
constexpr quint32 kMagic = 0x4d434f42;
constexpr quint32 kVersion = 1;
// A triangle in the file: 12 doubles, its target and its face.
constexpr qint64 kTriangleBytes = 12 * 8 + 1 + 4;
constexpr quint32 kTargets = 26;
// How long a change waits before it is written, so that a drag's steps are
// written a few times a second, not each.
constexpr int kWriteDelayMs = 300;

void setUp(QDataStream& stream) {
  stream.setVersion(QDataStream::Qt_6_0);
  stream.setByteOrder(QDataStream::LittleEndian);
  stream.setFloatingPointPrecision(QDataStream::DoublePrecision);
}

QDataStream& operator<<(QDataStream& stream, const gp_XYZ& xyz) { return stream << xyz.X() << xyz.Y() << xyz.Z(); }

QDataStream& operator>>(QDataStream& stream, gp_XYZ& xyz) {
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
  stream >> x >> y >> z;
  xyz.SetCoord(x, y, z);
  return stream;
}

} // namespace

QByteArray cubeBodyBytes(const KeptCubeBody& kept) {
  QByteArray bytes;
  if (!kept.mesh || kept.mesh->empty()) {
    return bytes;
  }
  bytes.reserve(static_cast<qsizetype>(kept.mesh->triangles.size()) * kTriangleBytes + 1024);
  QDataStream stream(&bytes, QIODevice::WriteOnly);
  setUp(stream);
  stream << kMagic << kVersion << kept.body << kept.file << kept.colors.body
         << static_cast<quint32>(kept.colors.faces.size());
  for (const auto& [face, color] : kept.colors.faces) {
    stream << static_cast<qint32>(face) << color;
  }
  stream << static_cast<quint32>(kept.mesh->triangles.size());
  for (const CubeBodyTriangle& triangle : kept.mesh->triangles) {
    for (const gp_XYZ& corner : triangle.corners) {
      stream << corner;
    }
    stream << triangle.normal << static_cast<quint8>(triangle.target) << static_cast<qint32>(triangle.face);
  }
  return bytes;
}

std::optional<KeptCubeBody> cubeBodyFromBytes(const QByteArray& bytes) {
  QDataStream stream(bytes);
  setUp(stream);
  quint32 magic = 0;
  quint32 version = 0;
  stream >> magic >> version;
  if (stream.status() != QDataStream::Ok || magic != kMagic || version != kVersion) {
    return std::nullopt;
  }
  KeptCubeBody kept;
  quint32 faces = 0;
  stream >> kept.body >> kept.file >> kept.colors.body >> faces;
  for (quint32 i = 0; i < faces && stream.status() == QDataStream::Ok; ++i) {
    qint32 face = -1;
    QColor color;
    stream >> face >> color;
    kept.colors.faces[face] = color;
  }
  quint32 count = 0;
  stream >> count;
  // The rest is the triangles and nothing else: checked before any memory is
  // taken for them.
  if (stream.status() != QDataStream::Ok || count == 0 ||
      stream.device()->bytesAvailable() != static_cast<qint64>(count) * kTriangleBytes) {
    return std::nullopt;
  }
  auto mesh = std::make_shared<CubeBodyMesh>();
  mesh->triangles.reserve(count);
  for (quint32 i = 0; i < count; ++i) {
    CubeBodyTriangle triangle;
    quint8 target = 0;
    qint32 face = -1;
    bool whole = true;
    for (gp_XYZ& corner : triangle.corners) {
      stream >> corner;
      const double distance = corner.Modulus();
      whole = whole && std::isfinite(distance) && distance <= 1.0 + 1e-6;
    }
    stream >> triangle.normal >> target >> face;
    const double length = triangle.normal.Modulus();
    whole = whole && std::isfinite(length) && std::fabs(length - 1.0) < 1e-6 && target < kTargets;
    if (!whole || stream.status() != QDataStream::Ok) {
      return std::nullopt;
    }
    triangle.target = static_cast<V3d_TypeOfOrientation>(target);
    triangle.face = face;
    mesh->triangles.push_back(triangle);
  }
  kept.mesh = std::move(mesh);
  return kept;
}

QString keptCubeBodyFile() {
  const QString settings = qEnvironmentVariable("MITCAD_SETTINGS_DIR");
  const QString place = settings.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation)
                                           : QDir(settings).absolutePath();
  // Never relative to the working directory, which may be a project's.
  return place.isEmpty() ? QString() : QDir(place).filePath(QStringLiteral("orientation-cube-body.bin"));
}

CubeBodyKeeper& CubeBodyKeeper::instance() {
  static CubeBodyKeeper keeper;
  return keeper;
}

CubeBodyKeeper::CubeBodyKeeper() {
  if (QCoreApplication::instance() != nullptr) {
    connect(QCoreApplication::instance(), &QCoreApplication::aboutToQuit, this, &CubeBodyKeeper::flush);
  }
}

const KeptCubeBody* CubeBodyKeeper::kept() {
  if (!m_loaded) {
    m_loaded = true;
    QFile file(keptCubeBodyFile());
    if (!file.fileName().isEmpty() && file.exists()) {
      if (file.open(QIODevice::ReadOnly)) {
        m_kept = cubeBodyFromBytes(file.readAll());
      }
      if (m_kept) {
        qDebug().noquote() << QStringLiteral("Orientation cube body loaded: %1 triangles")
                                  .arg(m_kept->mesh->triangles.size());
      } else {
        qWarning().noquote() << "Orientation cube body not loaded: its file cannot be read; the standard cube shows";
      }
    }
  }
  return m_kept ? &*m_kept : nullptr;
}

void CubeBodyKeeper::keep(KeptCubeBody body) {
  if (!body.mesh || body.mesh->empty()) {
    return;
  }
  const KeptCubeBody* now = kept();
  const bool same = now != nullptr && now->mesh == body.mesh && now->colors == body.colors &&
                    now->body == body.body && now->file == body.file;
  m_kept = std::move(body);
  if (same || m_waiting) {
    return; // nothing to write (another run of the design at most), or written with what waits
  }
  m_waiting = true;
  QTimer::singleShot(kWriteDelayMs, this, &CubeBodyKeeper::flush);
}

void CubeBodyKeeper::clear() {
  if (kept() == nullptr) {
    return;
  }
  m_kept.reset();
  m_waiting = false;
  const QString path = keptCubeBodyFile();
  if (QFile::exists(path) && !QFile::remove(path)) {
    qWarning().noquote() << "Orientation cube body's file not removed: the body shows again after a restart";
  }
  emit changed();
}

void CubeBodyKeeper::flush() {
  if (!m_waiting) {
    return;
  }
  m_waiting = false;
  if (!m_kept) {
    return;
  }
  if (write()) {
    m_failureTold = false;
    qDebug().noquote() << QStringLiteral("Orientation cube body kept: %1 triangles").arg(m_kept->mesh->triangles.size());
  } else if (!m_failureTold) {
    m_failureTold = true;
    emit notSaved();
  }
  emit changed();
}

void CubeBodyKeeper::reload() {
  m_kept.reset();
  m_waiting = false;
  m_loaded = false;
}

bool CubeBodyKeeper::write() const {
  const QString path = keptCubeBodyFile();
  if (path.isEmpty()) {
    qWarning().noquote() << "Orientation cube body not kept: no data folder";
    return false;
  }
  if (!QDir().mkpath(QFileInfo(path).absolutePath())) {
    qWarning().noquote() << "Orientation cube body not kept: the data folder cannot be made";
    return false;
  }
  const QByteArray bytes = cubeBodyBytes(*m_kept);
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    qWarning().noquote() << "Orientation cube body not kept:" << file.errorString();
    return false;
  }
  return true;
}

} // namespace mitcad
