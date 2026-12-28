// SPDX-License-Identifier: MIT
#pragma once

// Export Drawing Pack (mitcad#3493, app/COMMANDS.md "Export Drawing Pack"):
// the pack's files and the items of the rows and kinds chosen, from what a
// design offers a pack (the model's pack_items answer). Plain Qt Core,
// without the bridge (the dialog and its unit test); reading designs and
// writing the files are DrawingPack.hpp.

#include <QDateTime>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::pack {

// The kinds a row offers, as the survey's rows name them and the dialog's
// columns are: STEP, 3MF, the drawings as PDF, picked faces as DXF, the
// Flat Patterns as DXF.
enum class Kind { Step, ThreeMf, Drawings, Faces, FlatPatterns };
constexpr int kKindCount = 5;
// "step", "3mf", "drawings", "faces", "flat_patterns".
QString kindKey(Kind kind);
// The kind of a key; false for none.
bool kindOfKey(const QString& key, Kind* kind);

// A planar face picked in a design's window, for its outline as DXF (a
// design's planar faces are offered by its survey too, offeredFaces).
struct PickedFace {
  QString design; // the design's path in the project ('/')
  QString body;
  QString face;
  QString occurrence;
};

// One file of the pack.
struct Output {
  enum class State { Waiting, Written, Failed, Skipped };
  QString design;     // the design's path in the project ('/')
  QString version;    // the version it is read at: a commit id; empty: the saved file
  QString from;       // what it is, for people: "Bracket.mitcad: Body1 (STEP)"
  QJsonObject item;   // the export item (kind, the fields of its kind, stem)
  QString name;       // the file's name (pack_file_names)
  QString conflict;   // "", "duplicate", "exists"
  QString resolution; // "", "number", "skip", "replace"
  bool write = false; // its name is free, or what to do is chosen
  State state = State::Waiting;
  QString error; // why it was not written, in the model's words
  // What a file written says of the wings left out of it as their
  // structures' references (mitcad#7196, LeftOutWings.hpp); empty: none.
  QString note;
};

// The pack's options for its files.
struct Options {
  QString schema = QStringLiteral("ap214");      // STEP: ap214, ap242
  QString unit = QStringLiteral("mm");           // STEP: the file's length unit
  QString refinement = QStringLiteral("medium"); // 3MF: low, medium, high
};

// A file's extension for an item's kind: step, 3mf, pdf, dxf.
QString extensionOf(const QJsonObject& item);

// The export items of a survey row for a kind: the row's `step` or `3mf`
// item, its `drawings` or `flat_patterns`; for Faces those of `faces` on
// the row's bodies (a body row its own, a component row the bodies it
// places, the design row all), each named after its body's `face_stem`,
// and a face row's (offeredFaces) its own item. `rows` is the survey's,
// for the bodies' stems.
QJsonArray itemsOf(const QJsonObject& row, Kind kind, const QJsonArray& rows, const QVector<PickedFace>& faces);

// Why a row offers no item of a kind, in the model's words (its notes),
// or empty when it does; for Faces a body's "the body has no planar face".
QString noteOf(const QJsonObject& row, Kind kind);

// The planar faces a body row of the survey offers (its `faces`, the
// largest first; mitcad#3531), each as a row of its own: {"row": "face",
// "item": <the face_dxf item: body, face, name, index, area, stem>}. They
// let a pack carry faces of a design that is not open in a window.
QJsonArray offeredFaces(const QJsonObject& row);

// What makes a face item one face of its design: "<body>|<face>", with
// "|<occurrence>" when it has one.
QString faceKey(const QJsonObject& item);

// The pack-wide date and time before the items' names: 20261205-1430.
QString stamp(const QDateTime& when);

// The outputs chosen in a design's survey: `picks` lists, per row ("design",
// a component's or a body's uid), the kinds' keys (mitcad-cli pack's plan).
// Each output's `from` is "<file>: <item> (<kind>)".
QVector<Output> outputsOf(const QString& design, const QString& version, const QJsonObject& survey,
                          const QJsonArray& picks, const QVector<PickedFace>& faces);

// A line per output for logs: "<name> [<state>]".
QStringList describe(const QVector<Output>& outputs);

} // namespace mitcad::pack
