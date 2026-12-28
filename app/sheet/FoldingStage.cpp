// SPDX-License-Identifier: MIT
// The sheet_folding query's answer for the Folding panel (FoldingStage.hpp).
#include "FoldingStage.hpp"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <utility>

#include <QByteArray>
#include <QCoreApplication>
#include <QJsonValue>
#include <QtEndian>

#include "../framework/Language.hpp"

namespace mitcad::sheet {
namespace {

std::vector<int> integers(const QJsonValue& list) {
  std::vector<int> out;
  for (const QJsonValue& value : list.toArray()) {
    out.push_back(value.toInt());
  }
  return out;
}

QStringList texts(const QJsonValue& list) {
  QStringList out;
  for (const QJsonValue& value : list.toArray()) {
    out << value.toString();
  }
  return out;
}

// The fold numbers as the interface's language lists them, whatever the
// system's own language is.
QString listed(const std::vector<int>& numbers) { return foldNumbersText(numbers, QLocale(interfaceLanguage())); }

// A percentage this near a stop is at it: the slider's own steps are 0.1.
constexpr double kAtStop = 1e-3;

} // namespace

StageMesh::Look StageMesh::lookOf(std::size_t triangle) const {
  if (triangle >= owners.size() || owners[triangle] >= looks.size()) {
    return Look::Plain;
  }
  return looks[owners[triangle]];
}

QString StageMesh::log() const {
  if (empty()) {
    return QStringLiteral("Sheet stage: none");
  }
  const auto count = [this](Look look) { return std::count(looks.begin(), looks.end(), look); };
  return QStringLiteral("Sheet stage: %1 triangles, %2 turning, %3 meeting")
      .arg(static_cast<qulonglong>(triangles.size() / 3))
      .arg(static_cast<qlonglong>(count(Look::Turning)))
      .arg(static_cast<qlonglong>(count(Look::Met)));
}

std::vector<std::uint32_t> unpackedNumbers(const QString& base64) {
  const QByteArray bytes = QByteArray::fromBase64(base64.toLatin1());
  std::vector<std::uint32_t> out(static_cast<std::size_t>(bytes.size()) / 4);
  for (std::size_t i = 0; i < out.size(); ++i) {
    out[i] = qFromLittleEndian<quint32>(bytes.constData() + i * 4);
  }
  return out;
}

std::vector<float> unpackedFloats(const QString& base64) {
  static_assert(sizeof(float) == sizeof(std::uint32_t), "32-bit floats");
  const std::vector<std::uint32_t> numbers = unpackedNumbers(base64);
  std::vector<float> out(numbers.size());
  if (!numbers.empty()) {
    std::memcpy(out.data(), numbers.data(), numbers.size() * sizeof(float));
  }
  return out;
}

bool readStageMesh(const QJsonObject& answer, StageMesh& mesh) {
  const QJsonObject given = answer.value(QStringLiteral("mesh")).toObject();
  StageMesh read;
  read.points = unpackedFloats(given.value(QStringLiteral("points")).toString());
  read.normals = unpackedFloats(given.value(QStringLiteral("normals")).toString());
  if (read.points.empty() || read.points.size() % 3 != 0 || read.points.size() != read.normals.size()) {
    return false;
  }
  if (!given.contains(QStringLiteral("triangles"))) {
    // The same drawing, moved.
    if (mesh.points.size() != read.points.size()) {
      return false;
    }
    mesh.points = std::move(read.points);
    mesh.normals = std::move(read.normals);
    return true;
  }
  read.triangles = unpackedNumbers(given.value(QStringLiteral("triangles")).toString());
  read.owners = unpackedNumbers(given.value(QStringLiteral("owners")).toString());
  read.lines = unpackedNumbers(given.value(QStringLiteral("lines")).toString());
  const std::size_t vertices = read.vertices();
  const auto within = [vertices](std::uint32_t vertex) { return vertex < vertices; };
  if (read.triangles.empty() || read.triangles.size() != read.owners.size() * 3 || read.lines.size() % 2 != 0 ||
      !std::all_of(read.triangles.begin(), read.triangles.end(), within) ||
      !std::all_of(read.lines.begin(), read.lines.end(), within)) {
    return false;
  }
  read.looks.assign(static_cast<std::size_t>(given.value(QStringLiteral("walls")).toArray().size()),
                    StageMesh::Look::Plain);
  mesh = std::move(read);
  return true;
}

FoldUnderWay FoldUnderWay::fromJson(const QJsonObject& fold) {
  FoldUnderWay out;
  out.numbers = integers(fold.value(QStringLiteral("numbers")));
  out.angled = fold.value(QStringLiteral("degrees")).isDouble();
  out.degrees = std::abs(fold.value(QStringLiteral("degrees")).toDouble());
  out.of = std::abs(fold.value(QStringLiteral("of")).toDouble());
  out.walls = integers(fold.value(QStringLiteral("walls")));
  return out;
}

FoldingState FoldingState::fromJson(const QJsonObject& answer) {
  FoldingState out;
  out.percent = answer.value(QStringLiteral("percent")).toDouble();
  out.together = answer.value(QStringLiteral("together")).toBool();
  out.steps = answer.value(QStringLiteral("steps")).toInt();
  for (const QJsonValue& value : answer.value(QStringLiteral("folds")).toArray()) {
    if (value.toObject().value(QStringLiteral("number")).isDouble()) {
      ++out.folds;
    }
  }
  const QJsonValue fold = answer.value(QStringLiteral("fold"));
  out.turning = fold.isObject();
  if (out.turning) {
    out.fold = FoldUnderWay::fromJson(fold.toObject());
  }
  out.notes = texts(answer.value(QStringLiteral("notes")));
  out.stops.push_back(0.0);
  for (int step = 1; !out.together && step < out.steps; ++step) {
    out.stops.push_back(100.0 * step / out.steps);
  }
  out.stops.push_back(100.0);
  return out;
}

QString FoldingState::words() const {
  if (together || !turning) {
    return QCoreApplication::translate("Folding", "All folds at once");
  }
  if (fold.numbers.empty()) {
    if (!fold.angled) {
      return QCoreApplication::translate("Folding", "Rolled and formed faces");
    }
    // A bend with no line on the Flat Pattern has no number.
    return QCoreApplication::translate("Folding", "Bend without a number: %1 of %2").arg(degreesText(fold.degrees), degreesText(fold.of));
  }
  const QString numbers = listed(fold.numbers);
  const QString all = QString::number(folds);
  if (fold.numbers.size() == 1) {
    //: %1 the fold's number, %2 how many folds there are, %3 its angle now and %4 in the finished part, both with their unit ("45.0°").
    return QCoreApplication::translate("Folding", "Fold %1 of %2: %3 of %4")
        .arg(numbers, all, degreesText(fold.degrees), degreesText(fold.of));
  }
  //: %1 the numbers of the folds that turn together ("2 and 3"), %2 how many folds there are, %3 their angle now and %4 in the finished part, both with their unit ("45.0°").
  return QCoreApplication::translate("Folding", "Folds %1 of %2: %3 of %4")
      .arg(numbers, all, degreesText(fold.degrees), degreesText(fold.of));
}

double FoldingState::previousStop(double at) const {
  double found = 0.0;
  for (const double stop : stops) {
    if (stop < at - kAtStop) {
      found = std::max(found, stop);
    }
  }
  return found;
}

double FoldingState::nextStop(double at) const {
  for (const double stop : stops) {
    if (stop > at + kAtStop) {
      return stop;
    }
  }
  return 100.0;
}

QString foldNumbersText(const std::vector<int>& numbers, const QLocale& language) {
  QStringList words;
  for (const int number : numbers) {
    words << QString::number(number);
  }
  return language.createSeparatedList(words);
}

QString percentText(double percent) {
  return QStringLiteral("%1\u00a0%").arg(QLocale().toString(percent, 'f', 1));
}

QString degreesText(double degrees) {
  return QStringLiteral("%1°").arg(QLocale().toString(degrees, 'f', 1));
}

FoldingCollision FoldingCollision::fromJson(const QJsonObject& answer) {
  FoldingCollision out;
  out.notes = texts(answer.value(QStringLiteral("collision_notes")));
  const QJsonValue value = answer.value(QStringLiteral("collision"));
  if (!value.isObject()) {
    return out;
  }
  const QJsonObject collision = value.toObject();
  out.found = true;
  out.percent = collision.value(QStringLiteral("percent")).toDouble();
  const QJsonValue fold = collision.value(QStringLiteral("fold"));
  out.stepped = fold.isObject();
  if (out.stepped) {
    out.fold = FoldUnderWay::fromJson(fold.toObject());
  }
  for (const QJsonValue& wall : collision.value(QStringLiteral("walls")).toArray()) {
    out.walls.push_back(wall.toObject().value(QStringLiteral("owner")).toInt());
    out.names << wall.toObject().value(QStringLiteral("name")).toString();
  }
  return out;
}

QString FoldingCollision::words() const {
  if (!found) {
    return QCoreApplication::translate("Folding", "The sheet does not run into itself on its way.");
  }
  const QString first = names.value(0);
  const QString second = names.value(1);
  if (stepped && fold.angled && !fold.numbers.empty()) {
    const QString said = fold.numbers.size() == 1 ? QCoreApplication::translate("Folding", "The sheet runs into itself at fold %1, at %2: %3 meets %4.")
                                                  : QCoreApplication::translate("Folding", "The sheet runs into itself at folds %1, at %2: %3 meets %4.");
    return said.arg(listed(fold.numbers), degreesText(fold.degrees), first, second);
  }
  return QCoreApplication::translate("Folding", "The sheet runs into itself at %1 of the way: %2 meets %3.").arg(percentText(percent), first, second);
}

double playSeconds(int steps, bool together) {
  if (together) {
    return 3.0;
  }
  // A second and a quarter a fold, a part with many folds in half a minute.
  return std::clamp(1.25 * steps, 2.0, 30.0);
}

} // namespace mitcad::sheet
