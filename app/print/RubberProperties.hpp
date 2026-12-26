// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPoint>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "MaterialProperties.hpp"
#include "RubberLaw.hpp"

class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QPushButton;
class QTableWidget;

namespace mitcad {

class NoteRow;

// The Rubber group of the Materials window's General tab (mitcad#6862),
// under Mechanical and Thermal: the Law (Not a rubber, Neo-Hookean,
// Mooney–Rivlin, Yeoh), where its constants come from (Constants, Tensile
// test curve, Shore A hardness) and the fields that choice takes, the
// stresses in the design's unit. Under them what the model makes of the
// values (`rubber_fit`): the constants found, how far they lie from the
// points, up to which stretch they hold, a Shore A estimate marked as one
// with its source, and the fitted law drawn over the measured points.
//
// The model takes a rubber only whole, so the values typed are kept here
// until nothing is missing (RubberDraft); then they are tried with
// `rubber_fit`, and changeRequested gives them to the material. Values that
// give no usable law stay in their fields with the reason under them, and
// the material keeps what it had.
//
// Logs "Material rubber: <law>, <source>: <lines>" ("not a rubber",
// "missing: <what>", "refused: <why>") and "Material rubber chart:
// <chartLog>" when what it shows changes.
class RubberBox : public QWidget {
  Q_OBJECT

public:
  explicit RubberBox(QWidget* parent = nullptr);

  // Asks the model a query; throws what the model refuses.
  using Query = std::function<QJsonObject(const QJsonObject&)>;
  void setQuery(Query query) { m_query = std::move(query); }

  // The units the stresses show in.
  void setUnits(const MaterialUnits& units);
  // Shows the rubber of the material `id` (`rubber` of its properties, with
  // its Poisson's ratio). The same material with the same rubber again, as
  // after another value's change or a refusal, keeps what is typed.
  void setRubber(const QString& id, const QJsonObject& properties, bool editable);
  // Whether the group has a name the window's Search looks for.
  static bool matches(const QString& search);
  // The names Search finds the group by.
  static QStringList searchNames();
  // The label column as wide as the groups' above it.
  void setLabelWidth(int width);
  // The places of what is shown, "<prefix> rubber <law|source|c10|...|add|
  // remove> at x,y".
  QStringList places(const QString& prefix, const std::function<QString(QWidget*, const QPoint&)>& at) const;

signals:
  // The rubber changed whole: `edit_material`'s fields, a description for
  // the log.
  void changeRequested(const QJsonObject& change, const QString& what);
  // Fields came or went: the places logged are others.
  void fieldsChanged();

private:
  struct Field {
    QString key;
    QString name;
    bool stress = false;
    QWidget* row = nullptr;
    QLineEdit* edit = nullptr;
    QLabel* unit = nullptr;
  };

  MaterialUnit stressUnit() const { return m_units.unit(QStringLiteral("stress")); }
  // The controls as the draft says.
  void showDraft();
  void showField(Field& field);
  void fillCurve();
  void log(const QString& line);
  void lawChosen();
  void sourceChosen();
  void finish(int index);
  void curveEdited();
  // Tries the draft and, when it can be used and is not the material's,
  // asks for the change.
  void draftChanged();
  // What the model makes of the draft, in m_result.
  bool showFit();
  void setError(const QString& message);

  Query m_query;
  MaterialUnits m_units;
  QString m_id;
  QJsonObject m_stored; // the material's own
  // The change asked for last, until the material is shown again.
  std::optional<QJsonObject> m_sent;
  QJsonValue m_poissonsRatio;
  RubberDraft m_draft;
  bool m_editable = false;

  QFormLayout* m_form = nullptr;
  QLabel* m_lawLabel = nullptr;
  QComboBox* m_law = nullptr;
  QComboBox* m_source = nullptr;
  QVector<Field> m_fields;
  QWidget* m_curveBox = nullptr;
  QTableWidget* m_curve = nullptr;
  // The points the table stands for: filled again only when the draft's
  // differ or the unit changed, so that a point being typed stays.
  std::optional<QJsonArray> m_curveShown;
  QPushButton* m_add = nullptr;
  QPushButton* m_remove = nullptr;
  NoteRow* m_result = nullptr;
  QString m_logged;
};

} // namespace mitcad
