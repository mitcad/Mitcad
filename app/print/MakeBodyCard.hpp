// SPDX-License-Identifier: MIT
#pragma once

// The selected body on the Make tab (mitcad#1049; app/COMMANDS.md "The
// Make tab"): a section of the selection card under the selection's text
// with the body's 3D print settings and its material, as the Properties
// window shows them, from the widest choice to the body's own
// (mitcad#1239): the printer, the process profile, the material and every
// print value set on the body, its occurrences or its components rather
// than taken from a profile, each with the icon of the level that gives it
// (body, occurrence, component). The values are edited in the settings
// form's own fields (SettingField, mitcad#7719): a drop-down for a choice,
// Yes or No, a number with its unit, a color button. While the body prints
// 100 % sparse infill, or has an Infill Zone of 100 %, the pattern has a
// row wherever its value comes from, with the patterns that do not work at
// 100 % grayed and a warning when the one in effect is one of them. The
// printer is the whole design's (its root); the process, the material and
// the values are the body's. Each is edited here; the window asks the model
// and sets them (MainWindowMake.cpp), each one undo step. The printer and
// the process are chosen in
// searchable pickers as Send to Slicer's (PickerComboBox,
// profilePickerRows): the design's and the libraries' profiles, a
// library's copied into the design as it is chosen; their last rows open
// the Printers and the Processes managers. The material is chosen in the
// Material Picker of Send to Slicer's material rows (mitcad#1411,
// materialPickerRows): the materials with their swatches under where they
// live, the body's tagged Current, a library's copied into the design as
// it is given to the body; its last row, Edit materials…, opens the
// Materials window on the body's material. Add Print Value… under the
// values asks for a setting to add to the body (PrintValuePicker,
// mitcad#1178); a value set on the body has a remove button, which clears
// it there. On the bed (mitcad#2910) shows and changes how the body lies on
// the print bed, its print orientation: Automatic (none: the export lays it
// on a flat face of its own choice), a side of the body down (a direction
// in its own coordinates, which stays where the design's options change its
// faces), or the face Lay Flat set: Lay Flat lays the body on the planar
// face of it that is selected. Send to Slicer, the last row (mitcad#1377),
// opens Send to Slicer's panel with the card's body alone in Bodies. The
// Properties window stays for full editing.

#include <QGroupBox>
#include <QHash>
#include <QJsonValue>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include "PrintKeys.hpp"
#include "ProfilePickerRows.hpp"
#include "SlicerMaterialRows.hpp"

class QComboBox;
class QGridLayout;
class QLabel;

namespace mitcad {

class PickerComboBox;
class SettingField;

// A print value set on a level, as the card shows it; or the pattern of a
// body that prints 100 % infill (mitcad#7719, `fullInfill`), wherever it
// comes from.
struct MakeCardValue {
  QString set;   // "printer" or "process"
  QString key;   // the key map's ("perimeters")
  QString name;  // its plain name ("Walls")
  QString text;  // its value as shown ("5", "0.2 mm")
  QString level; // the level that sets it: body, occurrence or component
  QString owner; // that level's name ("Body1", "Root")
  QJsonValue value = QJsonValue(QJsonValue::Undefined); // as the model gives it; undefined: the slicer's default
  // Not set on a level, shown for 100 % infill: `profile` the process that
  // gives it (then without a level), empty for the slicer's default.
  bool fullInfill = false;
  QString profile;
  bool operator==(const MakeCardValue& other) const {
    return set == other.set && key == other.key && name == other.name && text == other.text &&
           level == other.level && owner == other.owner && value == other.value &&
           fullInfill == other.fullInfill && profile == other.profile;
  }
};

// What the card shows of one body.
struct MakeCardData {
  QString body; // the body's name
  // Its material: name, id and where it comes from (body, component or
  // default), its picker key ("<place>/<id>", the default's too), and the
  // materials it can have as Send to Slicer's material picker lists them
  // (mitcad#1411, materialPickerRows): the FDM plastics first, under This
  // design, Imported from <file>.3mf, This project, My library, Built-in.
  QString material;
  QString materialId;
  QString materialLevel;
  QString materialKey;
  QVector<MaterialPickerRow> materials;
  // The printer and process profiles it prints with ("Slicer default"
  // when none is chosen), their pickers' keys ("<place>/<id>"; empty for
  // none), the level that chose each and its name.
  QString printer;
  QString printerId;
  QString printerLevel;
  QString printerOwner;
  QString process;
  QString processId;
  QString processLevel;
  QString processOwner;
  // The printers and processes it can choose, as Send to Slicer's pickers
  // list them (mitcad#1239, profilePickerRows): the design's and the
  // libraries'; the printers under their vendors, the processes under
  // their printers, the body's printer's first (mitcad#1216), Any printer
  // last; no headings when none has a group.
  QVector<ProfilePickerRow> printers;
  QVector<ProfilePickerRow> processes;
  QVector<MakeCardValue> values;
  // The design's slicer (designDialectOf), whose numbers and percentages the
  // fields take, and what the body prints its sparse infill with, from any
  // level or profile (undefined: the slicer's default): the density, the
  // pattern, and whether an Infill Zone of it is 100 % (mitcad#7719).
  QString dialect;
  QJsonValue density = QJsonValue(QJsonValue::Undefined);
  QJsonValue pattern = QJsonValue(QJsonValue::Undefined);
  bool fullZone = false;
  // How it lies on the print bed, its print orientation (mitcad#2910):
  // "face" (a print bed face), "down" (a direction: `down`, three numbers
  // in the body's own coordinates) or empty for none, when the export lays
  // it on a flat face of its own choice; why it cannot be used (empty: it
  // can); and the planar face of the body that is selected (its name;
  // empty when the selection is no planar face of it), which Lay Flat
  // lays it on.
  QString orientation;
  QVector<double> down;
  QString orientationError;
  QString selectedFace;
  // Its print appearance (mitcad#6169): the relief's depth as shown ("0.5
  // mm"); empty without one.
  QString printDepth;

  bool operator==(const MakeCardData& other) const {
    return body == other.body && material == other.material && materialId == other.materialId &&
           materialLevel == other.materialLevel && materialKey == other.materialKey && materials == other.materials &&
           printer == other.printer &&
           printerId == other.printerId && printerLevel == other.printerLevel && printerOwner == other.printerOwner &&
           process == other.process && processId == other.processId && processLevel == other.processLevel &&
           processOwner == other.processOwner && printers == other.printers && processes == other.processes &&
           values == other.values && dialect == other.dialect && density == other.density &&
           pattern == other.pattern && fullZone == other.fullZone && orientation == other.orientation && down == other.down &&
           orientationError == other.orientationError && selectedFace == other.selectedFace &&
           printDepth == other.printDepth;
  }
  bool operator!=(const MakeCardData& other) const { return !(*this == other); }
};

// The card's one-line summary for the UI tests' log: "Body1: material PLA
// (component Root); printer Bench (component Root); process Standard
// (component Root); own: Walls = 5 (body Body1); on the bed: automatic"
// (mitcad#2910: "a face", "top down", "another direction", with
// " (not used)" when it cannot be used); at the end "; at 100 % infill:
// Sparse infill pattern = Slicer default" for a pattern shown for that alone
// (mitcad#7719).
QString makeCardSummary(const MakeCardData& data);

// The side of a body a direction down onto the bed names (mitcad#2910), in
// the body's own coordinates: "bottom" (−Z), "top" (+Z), "front" (−Y),
// "back" (+Y), "left" (−X), "right" (+X); empty for another direction.
QString makeCardDownSide(const QVector<double>& down);
// The direction down onto the bed of a side named so; empty for another
// name.
QVector<double> makeCardSideDown(const QString& side);

// A picker of the card for the UI tests' log (mitcad#1216, mitcad#1239):
// its rows under their headings, the processes "Bench Y: Shared, Strong |
// Bench X: Fine | Any printer: Draft", the printers "Acme Lab: Acme Lab
// X1 | Other: Bench"; the names alone, "Fine, Draft", without groups.
QString makeCardChoiceList(const QVector<ProfilePickerRow>& rows);

// The icon of a level in app/icons, as the Properties window's Source
// column has it: body, insert-component (an occurrence), component;
// settings for a value without a level (a default).
QString makeCardLevelIcon(const QString& level);

class MakeBodyCard : public QGroupBox {
  Q_OBJECT

public:
  explicit MakeBodyCard(QWidget* parent = nullptr);

  // The key table its fields are made from; before the first setData.
  void setKeys(const PrintKeyTable& keys) { m_keys = keys; }
  const PrintKeyTable& keys() const { return m_keys; }

  // Shows the body's data; the rows are made again only when it changed,
  // so that a field being edited keeps its place. True when it changed.
  bool setData(const MakeCardData& card);
  const MakeCardData& data() const { return m_data; }
  // A setting added without a value to start from (the slicer's default:
  // mitcad#1178): a body row on Slicer default, shown until a value typed
  // or chosen there is set (the data then has it), another body is shown or
  // its remove button drops it. `value.level` is "body".
  void addPending(const MakeCardValue& value);
  const MakeCardValue& pending() const { return m_pending; }
  // Whether the card has a value's field.
  bool shows(const QString& key) const { return m_fields.contains(key); }
  // Gives a value's field the keyboard, its text selected, and opens the
  // list of a choice on Slicer default (SettingField::startEditing); false
  // when the card has no such field.
  bool focusValue(const QString& key);
  // The rows made again from the data: after a refused change, whose field
  // shows what was asked for.
  void reset() { rebuild(); }
  // Whether Send to Slicer can start now (mitcad#1377): its button is
  // greyed where the command is.
  void setSendEnabled(bool enabled);
  // The places of its fields in the main window's coordinates, for the UI
  // tests: "Make card printer at x,y", "Make card process at x,y", "Make
  // card material at x,y", "Make card value perimeters at x,y", "Make
  // card remove perimeters at x,y" (a value set on the body), "Make card
  // add value at x,y", "Make card send to slicer at x,y" (mitcad#1377,
  // with " (disabled)" after it while greyed), "Make card on the bed at
  // x,y" and "Make card lay flat at x,y" (mitcad#2910, " (disabled)" too);
  // each value's level icon, "Make card value
  // perimeters icon body"; and its rows' names from the top, "Make card
  // rows: Printer, Process, Material, Walls, On the bed" (mitcad#1239).
  QStringList places() const;
  // Whether the rows made last are shown, so that places() gives where
  // they are (mitcad#2189): rows made again are shown by a call Qt queues
  // after them, and until then the layout gives them no place.
  bool rowsShown() const;

signals:
  // Another material chosen, or another printer or process profile (its
  // picker key, "<place>/<id>"): the printer for the whole design, the
  // process and the material for the body.
  void materialChosen(const QString& key);
  // The Material picker's last row, Edit materials… (mitcad#1411): the
  // Materials window on the body's material.
  void materialsRequested();
  void printerChosen(const QString& key);
  void processChosen(const QString& key);
  // A picker's last row, Printers… or Processes… (`kind` printer or
  // process): the manager on `key`, the one chosen now (empty: none).
  void managerRequested(const QString& kind, const QString& key);
  // A value typed and confirmed (Enter, or the field left changed), or
  // chosen.
  void valueEdited(const QString& set, const QString& key, const QJsonValue& value);
  // Add Print Value… clicked.
  void addValueRequested();
  // A body value's remove button clicked, or its field emptied (not a
  // pending one's: the card drops that itself).
  void valueRemoved(const QString& set, const QString& key, const QString& name);
  // Send to Slicer clicked (mitcad#1377).
  void sendRequested();
  // On the bed changed (mitcad#2910): "automatic" (no print orientation)
  // or a side that goes down ("top", makeCardSideDown).
  void orientationChosen(const QString& side);
  // Lay Flat clicked (mitcad#2910): the body on the selected face.
  void layFlatRequested();
  // The print appearance's button clicked (mitcad#6169): its tool.
  void printAppearanceRequested();

private:
  void rebuild();
  QLabel* levelIcon(const QString& level, const QString& owner);
  // A value's field: the settings form's, as wide as the card.
  SettingField* valueField(const MakeCardValue& value, bool pending);
  // A printer or process picker (`kind`) of the rows, on `current`.
  PickerComboBox* profilePicker(const QString& kind, const QVector<ProfilePickerRow>& rows, const QString& current,
                                const QString& currentName);
  // The Material picker (mitcad#1411) on the body's material.
  PickerComboBox* materialPicker();
  // On the bed (mitcad#2910): the body's print orientation.
  QComboBox* orientationPicker();

  PrintKeyTable m_keys;
  MakeCardData m_data;
  MakeCardValue m_pending; // key empty: none
  bool m_hasData = false;
  QGridLayout* m_grid = nullptr;
  PickerComboBox* m_printer = nullptr;
  PickerComboBox* m_process = nullptr;
  PickerComboBox* m_material = nullptr;
  QHash<QString, SettingField*> m_fields; // the values' fields, by key
  QHash<QString, QWidget*> m_removes;     // the body values' remove buttons, by key
  QHash<QString, QString> m_icons;        // the values' level icons, by key
  QWidget* m_add = nullptr;               // Add Print Value…
  QWidget* m_send = nullptr;              // Send to Slicer (mitcad#1377)
  bool m_sendEnabled = true;
  QComboBox* m_orientation = nullptr;     // On the bed (mitcad#2910)
  QWidget* m_layFlat = nullptr;           // Lay Flat (mitcad#2910)
  QWidget* m_printAppearance = nullptr;   // the print appearance (mitcad#6169); null without one
};

} // namespace mitcad
