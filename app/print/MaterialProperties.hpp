// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPoint>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

class QComboBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QTableWidget;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

class CommandContext;
class MachiningBox;
class RubberBox;

// A unit of a material's values (mitcad#1213, the `material_units` query):
// its symbol and how a value in the model's unit (g/cm³, MPa, °C,
// µm/(m·°C)) becomes one in it: value * scale + offset.
struct MaterialUnit {
  QString symbol;
  double scale = 1.0;
  double offset = 0.0;
  double shown(double model) const { return model * scale + offset; }
  double model(double shown) const { return (shown - offset) / scale; }
};

// The units a design shows its materials' values in (mitcad#1213): its
// system's (a metric design MPa, g/cm³ and µm/(m·°C), an inch design psi,
// lb/in³ and µin/(in·°F)), temperatures in the user's preferred unit
// (Preferences › General); and the properties and printing values a
// material shows, in their order.
struct MaterialUnits {
  QString system = QStringLiteral("metric");
  QString temperature = QStringLiteral("C");
  // By quantity: density, stress, temperature, expansion, ratio.
  QHash<QString, MaterialUnit> quantities;
  // {key, name, group, group_title, quantity}, Mechanical then Thermal.
  QJsonArray properties;
  // The properties that are lists of points (mitcad#3353: the
  // stress–strain curve; mitcad#6150: the S-N curve): {key, name, group, group_title, strain_name,
  // stress_name, stress_quantity, max_points}.
  QJsonArray curves;
  // The print settings' {key, name}: the extruder and the bed temperature.
  QJsonArray printing;

  MaterialUnit unit(const QString& quantity) const;
  // The `material_units` query's answer.
  static MaterialUnits fromAnswer(const QJsonObject& answer);
  // Asked of the model: the design's system, temperatures in the
  // preferred unit; the model's units when the query fails.
  static MaterialUnits ask(const CommandContext& model);
};

// The temperature unit the user prefers (Preferences › General, the
// setting units/temperature, mitcad#1213): "C" or "F".
QString preferredTemperatureUnit();
// Gives the model the preferred temperature unit (mitcad#1213): every
// temperature of materials it writes follows it, parts lists and bills of
// materials too. At start and when the preference changes.
void applyTemperaturePreference();

// A material's value as its fields show it: at most six significant
// digits, without trailing zeros ("29007500", "0.3", "6.66667").
QString materialValueText(double value);

// What a material's reference says (mitcad#1213): "material-properties
// dataset, 6061, T6"; empty without one.
QString materialReferenceText(const QJsonObject& fields);

// A material's stress–strain curve in one line (mitcad#3353): its points
// as "strain stress" pairs, the stresses in `unit`, "0.00125 250; 0.01 290
// MPa"; empty without points.
QString materialCurveText(const QJsonArray& points, const MaterialUnit& unit);

// A material's mechanical, thermal and printing values on the General tab
// of the Materials window (mitcad#1213): Mechanical (Young's modulus,
// Poisson's ratio, yield strength, tensile strength, endurance limit and,
// mitcad#3353, the stress–strain curve as a table of points: Strain and
// True stress, Add Point and Remove Point under it, and, mitcad#6150, the
// S-N curve: Cycles and Stress amplitude), Thermal (maximum service temperature,
// coefficient of thermal expansion) and, for an FDM plastic, Printing (the
// print settings' extruder and bed temperatures: the same values as the
// Filament tab's, no second set), Machining (mitcad#7215: what it cuts like
// and its own cutting values, MachiningProperties.hpp) and Rubber
// (mitcad#6862: the law of a rubber or a TPU, RubberProperties.hpp), each a field with its unit in the
// design's units; a value not given is empty with the placeholder "Not
// given", never 0. Then where the values came from (the reference) and
// one line to check them against the supplier's data. A field is saved
// at Enter or when it is left: changeRequested
// with `edit_material`'s `properties` or `filament` in the model's units,
// an emptied field as null. The curve is saved whole when a point's cell is
// left with every point given (an empty row is left out, a half-filled one
// waits for its other value), an empty table as null. A value that is not
// a number is refused under the fields.
class MaterialPropertiesBox : public QWidget {
  Q_OBJECT

public:
  explicit MaterialPropertiesBox(QWidget* parent = nullptr);

  // The units the fields show (a design's).
  void setUnits(const MaterialUnits& units);
  // Asks the model a query, for what it makes of a rubber's values
  // (mitcad#6862) and for the shop's cutting values (mitcad#7215); throws what the model refuses.
  void setQuery(std::function<QJsonObject(const QJsonObject&)> query);
  // Shows a material's values (its fields as the `materials` query or a
  // library item gives them); `printing` shows the Printing group.
  void setMaterial(const QJsonObject& fields, bool editable, bool printing);
  // A refusal of the model, under the fields.
  void setError(const QString& text);
  // While the window's Search filters the General tab (mitcad#1228): only
  // the fields whose names contain `search`, their groups' headings, and
  // the source and caution lines when a field is shown. Empty: every one.
  void setSearch(const QString& search);
  // What the fields show, in one line: "Young's modulus 29007500 psi |
  // Poisson's ratio not given | ..." (the log, UI tests).
  QString shownText() const;
  // The fields' places, "<prefix> property <key> at x,y"; the curve's
  // table as a property, its buttons "<prefix> curve add at x,y" and
  // "<prefix> curve remove at x,y", the S-N curve's "<prefix> sn_curve add
  // at x,y" and "<prefix> sn_curve remove at x,y"; the Rubber group's
  // "<prefix> rubber <name> at x,y".
  QStringList places(const QString& prefix, const std::function<QString(QWidget*, const QPoint&)>& at) const;

signals:
  // A value changed: `edit_material`'s fields, a description for the log.
  void changeRequested(const QJsonObject& change, const QString& what);
  // The Rubber group's fields came or went: the places are others.
  void fieldsChanged();

private:
  struct Field {
    QString key;
    QString name;
    QString quantity;
    bool printing = false;
    QLineEdit* edit = nullptr;
    QLabel* unit = nullptr;
    QLabel* label = nullptr;
    QString shown; // the text shown for the material's value
    bool given = false;
  };

  // A curve's table, its label and buttons (mitcad#3353: the stress–strain
  // curve; mitcad#6150: the S-N curve).
  struct Curve {
    // The stress–strain curve, whose buttons and places have no key in
    // their names.
    bool isFirst() const { return key == QStringLiteral("stress_strain_curve"); }
    QString key;
    QString name;
    QString quantity; // the stress's
    QLabel* label = nullptr;
    QWidget* box = nullptr;
    QTableWidget* table = nullptr;
    QPushButton* add = nullptr;
    QPushButton* remove = nullptr;
    // The points the table stands for, in the model's units: those shown
    // or last sent. The table is filled again only when the material's
    // differ, so a point being typed is kept.
    QJsonArray shown;
    bool stale = true; // filled again at the next setMaterial
    int group = -1;    // its heading in m_groups
  };

  void rebuild();
  void finish(int index);
  void addCurve(const QJsonObject& entry);
  void fillCurve(Curve& curve, const QJsonArray& points);
  // A cell of the curve (its index) was left: the whole curve saved when
  // complete.
  void curveEdited(qsizetype index);
  // The rows shown: Printing for an FDM plastic, those Search finds.
  void applyVisibility();

  MaterialUnits m_units;
  QVector<Field> m_fields;
  QVector<Curve> m_curves;
  // The groups' headings and their fields' indices (Mechanical, Thermal,
  // Printing), a heading shown with any of its fields.
  QVector<std::pair<QLabel*, QVector<int>>> m_groups;
  QString m_search; // setSearch's
  QWidget* m_rows = nullptr;
  MachiningBox* m_machining = nullptr;
  RubberBox* m_rubber = nullptr;
  QLabel* m_reference = nullptr;
  QLabel* m_caution = nullptr;
  QLabel* m_error = nullptr;
  QJsonObject m_fieldsShown;
  bool m_editable = false;
  bool m_printing = false;
};

// Browse Material Dataset… (mitcad#1213, New ▾ of the Materials window):
// the bundled material dataset searched offline (the `material_dataset`
// query), materials and grades picked, the current one's values shown in
// the design's units; Create makes the user's own material of each one
// picked (mitcad#1706: Ctrl and Shift pick several, Select All every one
// the search shows). Grades lists all of them, or the European or the
// American grades alone (mitcad#7235), remembered in the settings
// (`materials/datasetRegion`). A European grade says of each value what it
// is (a least or a typical one, the thicknesses it holds for) and lists the
// sources by the numbers beside the values. A number and its unit
// stay on one line (mitcad#7498). Says where the values come from and to
// check them against the supplier's data. Logs "Material dataset opened: <n> materials", "Material
// dataset search: <text>, <n> shown", "Material dataset grades: <All |
// European | American>, <n> shown", "Material dataset selected: <name>:
// <values>", "Material dataset picked: <n>: <name> | <name>" and the
// places "Material dataset search at x,y", "Material dataset item <name>
// at x,y", "Material dataset create at x,y", "Material dataset select all
// at x,y" in the main window's coordinates.
class MaterialDatasetDialog : public QDialog {
  Q_OBJECT

public:
  // `wanted`: the text it opens searching for (mitcad#7235, the Materials
  // window's search carried on).
  MaterialDatasetDialog(const CommandContext& model, const MaterialUnits& units, const QString& wanted,
                        QWidget* parent = nullptr);

  // The picked entries' ids (`aluminum/6061/t6`) and names, in the list's
  // order; empty when none.
  QStringList chosenIds() const;
  QStringList chosenNames() const;

protected:
  void showEvent(QShowEvent* event) override;

private:
  void search(const QString& text);
  void showSelected();
  void picked();
  void logPlaces();
  QList<QTreeWidgetItem*> pickedRows() const;

  const CommandContext& m_model;
  MaterialUnits m_units;
  QJsonObject m_about;   // the `material_dataset` query's answer: name, licence, caution
  QJsonArray m_entries; // the search's
  QLineEdit* m_search = nullptr;
  QComboBox* m_region = nullptr; // All, European, American
  QTreeWidget* m_list = nullptr;
  QLabel* m_details = nullptr;
  QLabel* m_sources = nullptr; // the current one's sources, with their addresses as links
  QPushButton* m_create = nullptr;
  QPushButton* m_selectAll = nullptr;
  QString m_loggedSelected;
  QString m_loggedPicked;
  QString m_loggedPlaces;
};

} // namespace mitcad
