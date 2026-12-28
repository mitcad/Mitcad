// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <utility>

#include <QJsonObject>
#include <QPoint>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "MaterialProperties.hpp"

class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;

namespace mitcad {

// The Machining group of the Materials window's General tab (mitcad#7215),
// under Mechanical and Thermal: Cuts Like, the cutting group whose speeds
// and feeds the material takes (Not Set: it has none), and nine cutting
// values of its own. An empty one shows what applies and from where, "120
// from your shop" (the Cutting Data tab of the CNC libraries) or "120 from
// MitCad"; a typed one goes over both. Speeds and feeds in the design's
// system: m/min and mm, or ft/min and in.
//
// Logs "Material machining: <Cuts Like>: <field> <value> | …" when what it
// shows changes.
class MachiningBox : public QWidget {
  Q_OBJECT

public:
  explicit MachiningBox(QWidget* parent = nullptr);

  // Asks the model a query; throws what the model refuses.
  using Query = std::function<QJsonObject(const QJsonObject&)>;
  void setQuery(Query query) { m_query = std::move(query); }
  void setUnits(const MaterialUnits& units) { m_inch = units.system != QStringLiteral("metric"); }
  // Shows a material's `machining`; empty fields what applies for its group.
  void setMachining(const QJsonObject& machining, bool editable);
  // Whether the group has a name the window's Search looks for.
  static bool matches(const QString& search);
  // The label column as wide as the groups' above it.
  void setLabelWidth(int width);
  // The places of what is shown, "<prefix> machining <group|carbide_vc|...>
  // at x,y".
  QStringList places(const QString& prefix, const std::function<QString(QWidget*, const QPoint&)>& at) const;

signals:
  // A value changed: `edit_material`'s fields, a description for the log.
  void changeRequested(const QJsonObject& change, const QString& what);
  // The fields came or went: the places logged are others.
  void fieldsChanged();
  // A value that is no number: said under the fields.
  void refused(const QString& message);

private:
  struct Field {
    QString key;
    QString name;
    bool speed = false; // a cutting speed; else a feed's length
    QWidget* row = nullptr;
    QLineEdit* edit = nullptr;
    QLabel* unit = nullptr;
    QString shown; // the text shown for the material's own value
  };

  MaterialUnit unitOf(const Field& field) const;
  void finish(int index);

  Query m_query;
  bool m_inch = false;
  bool m_editable = false;
  QJsonObject m_machining;
  QFormLayout* m_form = nullptr;
  QLabel* m_groupLabel = nullptr;
  QComboBox* m_group = nullptr;
  QVector<Field> m_fields;
  QString m_logged;
};

} // namespace mitcad
