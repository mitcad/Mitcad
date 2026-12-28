// SPDX-License-Identifier: MIT
#pragma once

// What Machines and Tools…' sources share (CamMachinesDialog.cpp, the
// window and its machines; CamToolTable.cpp, its tool table, mitcad#2839;
// CamMachinesShared.cpp, the fields that keep the length they show and the
// refusal of one without a length): reading the model's JSON, the tools'
// shapes in words, and the host of a window on a machine library.

#include <functional>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "CamMachinesDialog.hpp"

class QLineEdit;

namespace mitcad::cammachines {

// The tool table's rows (CamMachinesDialog::showMachine): the tool's number
// (Qt::UserRole), its shape's kind (kShapeRole) and, in a column of a
// number or a length, the value it sorts by (kSortRole).
inline constexpr int kShapeRole = Qt::UserRole + 1;
inline constexpr int kSortRole = Qt::UserRole + 2;

QString text(const QJsonObject& object, const char* key);
double numberOf(const QJsonObject& object, const char* key, double fallback = 0.0);
// A number without trailing zeros, as typed back into a field.
QString plain(double value);
// A stored length (or a feed, a length per minute) shown in a field as
// `shown`, its text in the design's unit; shownLength gives it back exactly
// while the field still has that text (mitcad#6456: 600 mm shown as 23.622
// in stays 600 mm), none once it was edited.
void showLength(QLineEdit* edit, const QString& shown, double millimetres);
std::optional<double> shownLength(const QLineEdit* edit);
// The refusal of a field, `what`, that has no length in it, with a length as
// it could be typed in the design's `unit`: "Stick-Out needs a length, such
// as 25 mm or 1 in.", in an inch design "… such as 1 in."; each number
// joined to its unit in every language (mitcad#6774).
QString lengthRefusal(const QString& what, const QString& unit);
// The tool shapes by the model's kinds, and a lathe's tool kinds.
const QStringList& shapeKinds();
const QStringList& latheKinds();
QString shapeName(const QString& kind);
// What `diameter`, `flute_length` and `length` are called for tools of
// `kinds`, as Edit Tool names them: a lathe tool's are its holder's size (a
// boring bar's diameter), its depth of cut and its overhang. For a list
// with lathe tools and others, words that say both.
struct SizeNames {
  QString diameter;
  QString fluteLength;
  QString length;
};
SizeNames sizeNames(const QStringList& kinds);
// Whether a machine (`cam_machines`' `machine`) is a lathe, and one whose
// C axis and live tools mill (mitcad#2067).
bool isLathe(const QJsonObject& body);
bool latheMills(const QJsonObject& body);
// A machine's tools as stored (millimetres), and those of `numbers` in
// that order.
QJsonArray toolsOf(const QJsonObject& machine);
QJsonArray toolsOf(const QJsonObject& machine, const QList<int>& numbers);
// A machine as `cam_machine_put` and the `cam_tools_*` queries take it:
// without what `cam_machines` adds (`used_by`, a library's `version`).
QJsonObject putForm(QJsonObject machine);
// `cam_machines` of a host, or none (logged) when it cannot be read.
QJsonArray machinesOf(const CamMachinesDialog::Host& host);
// "T3 6 mm flat end mill": a tool for a list in a message.
QString toolLabel(int number, const QString& name);
// The first lines of a list, "…" for the rest.
QString listed(const QStringList& lines, int most = 15);
// The window's host on a machine library (`design.library`): `cam_machines`
// reads the library's machines whole (`cam_library`,
// `cam_library_machine`), `cam_tool_uses` finds no operations, and the
// window's machine and tool commands write its files (`cam_library_put`, …);
// the design does not change.
CamMachinesDialog::Host libraryHost(const CamMachinesDialog::Host& design);
// A library in words: "My library", "This project's library".
QString libraryLabel(const QString& library);

} // namespace mitcad::cammachines
