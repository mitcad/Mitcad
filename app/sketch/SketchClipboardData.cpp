// SPDX-License-Identifier: MIT
// What the clipboard holds of sketch and drafting geometry (mitcad#788,
// mitcad#4750, mitcad#4754; app/COMMANDS.md "2D drafting: sketch interop"):
// a sketch's copy (the model's `sketch_fragment` answer, whose `clip` is
// the same curves as a drafting clip) and a drawing's copy (the model's
// drafting clip), each under its own type. The clipboard holds the latest
// copy of either; where it cannot be written (a session without a desktop,
// as the Windows UI tests' SSH session 0) the application keeps that
// latest copy itself, used only while the clipboard holds nothing at all,
// so that what another application copied since is never replaced by it.
// Plain Qt Gui, read by the unit test sketch_drafting_clip. Also what a
// Paste preview draws of a copy (mitcad#5190).
#include "SketchClipboard.hpp"

#include <utility>
#include <vector>

#include <QClipboard>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QMimeData>
#include <QString>

namespace mitcad::sketch {
namespace {

// The clipboard type of a sketch fragment: the model's `sketch_fragment`
// answer as JSON. Nothing else goes with it (no text), so other
// applications see nothing they would take for theirs.
const char* const kSketchFragmentMime = "application/x-mitcad-sketch-fragment+json";
// The clipboard type of a drafting clip (mitcad#4750): the JSON of the
// model's clip, which any design's command line pastes.
const char* const kDraftingClipMime = "application/x-mitcad-drafting";

// The last copy put on the clipboard in this run, with its type.
struct KeptCopy {
  QString type;
  QByteArray json;
};

KeptCopy& keptCopy() {
  static KeptCopy kept;
  return kept;
}

void put(const char* type, const QByteArray& json) {
  const QString name = QString::fromLatin1(type);
  keptCopy() = KeptCopy{name, json};
  if (QClipboard* clipboard = QGuiApplication::clipboard()) {
    auto* data = new QMimeData;
    data->setData(name, json);
    clipboard->setMimeData(data); // the clipboard owns it
  }
}

V2 pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return V2{xy.at(0).toDouble(), xy.at(1).toDouble()};
}

// The polylines of an answer's `key`, each of at least two points.
void addPaths(std::vector<PastePath>& paths, const QJsonObject& answer, const QString& key, bool construction) {
  for (const QJsonValue& line : answer.value(key).toArray()) {
    PastePath path;
    path.construction = construction;
    for (const QJsonValue& p : line.toArray()) {
      path.points.push_back(pointOf(p));
    }
    if (path.points.size() >= 2) {
      paths.push_back(std::move(path));
    }
  }
}

QByteArray taken(const char* type, QString* source) {
  const QString name = QString::fromLatin1(type);
  const QClipboard* clipboard = QGuiApplication::clipboard();
  const QMimeData* data = clipboard != nullptr ? clipboard->mimeData() : nullptr;
  if (data != nullptr && data->hasFormat(name)) {
    if (source != nullptr) {
      *source = QStringLiteral("the clipboard");
    }
    return data->data(name);
  }
  const KeptCopy& kept = keptCopy();
  if ((data == nullptr || data->formats().isEmpty()) && kept.type == name && !kept.json.isEmpty()) {
    if (source != nullptr) {
      *source = QStringLiteral("the application (the clipboard is empty)");
    }
    return kept.json;
  }
  return {};
}

} // namespace

void putSketchFragment(const QByteArray& json) { put(kSketchFragmentMime, json); }

QByteArray sketchFragmentOnClipboard(QString* source) { return taken(kSketchFragmentMime, source); }

void putDraftingClip(const QByteArray& json) { put(kDraftingClipMime, json); }

QByteArray draftingClipOnClipboard(QString* source) { return taken(kDraftingClipMime, source); }

std::vector<PastePath> pastePaths(const QJsonObject& answer) {
  std::vector<PastePath> paths;
  addPaths(paths, answer, QStringLiteral("outline"), false);
  addPaths(paths, answer, QStringLiteral("construction"), true);
  return paths;
}

std::vector<V2> pastePoints(const QJsonObject& answer) {
  std::vector<V2> points;
  for (const QString& key : {QStringLiteral("points"), QStringLiteral("construction_points")}) {
    for (const QJsonValue& p : answer.value(key).toArray()) {
      points.push_back(pointOf(p));
    }
  }
  return points;
}

QByteArray draftingClipOfFragment(const QByteArray& answer) {
  const QJsonObject clip = QJsonDocument::fromJson(answer).object().value(QStringLiteral("clip")).toObject();
  if (clip.value(QStringLiteral("entities")).toArray().isEmpty()) {
    return {};
  }
  return QJsonDocument(clip).toJson(QJsonDocument::Compact);
}

} // namespace mitcad::sketch
