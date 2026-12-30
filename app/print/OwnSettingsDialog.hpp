// SPDX-License-Identifier: MIT
#pragma once

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "PrintKeys.hpp"

class QLabel;
class QPushButton;

namespace mitcad {

class DocumentHost;
class NozzleAssignments;
class SettingsForm;

// A body's, an occurrence's or a component's own process settings
// (mitcad#655), edited in the same tabbed settings form as a process, as a
// slicer edits an object's settings: a small non-modal window titled
// "Body1 · Own settings" that follows the model. Every process key can be set
// from its tab; the owner's own values show set, the rest show what the
// owner prints with as their placeholders. A change is `set_property` of
// the owner's `Print Process` (emptying a field or ↺ `remove_property`),
// one undo step each. 3D Print's own-settings links and Property Sets'
// Edit… on Process open it.
//
// Logs `Own settings opened: <title>`, `Own setting <owner> <key> = <text>`
// (`cleared`), refusals `Own settings: <key> refused: <reason>` and the
// form's places as `Own settings field <key> at x,y` (`clear <key>`, `tab
// <category>`, `search`, `advanced`) with `Own settings close at x,y`.
class OwnSettingsDialog : public QDialog {
  Q_OBJECT

public:
  OwnSettingsDialog(DocumentHost& host, QWidget* parent = nullptr);
  ~OwnSettingsDialog() override;

  // Whose settings: the owner's uid (a body, an occurrence, a component)
  // and its name as the design shows it; `occurrence` the path of the
  // occurrence a body is shown in, or of the occurrence (printSettingsQuery).
  void setOwner(const QString& owner, const QString& name, const QString& occurrence = QString());
  QString owner() const { return m_owner; }
  // A print plate's own settings instead (mitcad#1050, Plates…): the
  // plate's id and name, the window titled "Vase · Plate settings". Its
  // values show set, what the design prints with otherwise as the
  // placeholders; a change is `edit_print_plate` with the value (null:
  // cleared), one undo step each. Logs `Plate setting <plate> <key> =
  // <text>` (`cleared`); the places as for an owner. Over them the nozzles
  // of the plate's filaments (mitcad#6676, NozzleAssignments), on a printer
  // of several nozzles or when some are assigned: `edit_print_plate` with
  // `nozzles`, one undo step each, logged `Plate nozzles <plate> = <text>`
  // (`cleared`). No plate (an empty id): the one print of a design without
  // plates, which has the nozzles alone.
  void setPlate(const QString& plate, const QString& name);
  QString plate() const { return m_plate; }
  // Shows the owner's values as the model has them now.
  void refresh();

protected:
  void showEvent(QShowEvent* event) override;

private:
  // The `print_settings` query of the owner.
  QJsonObject query() const;
  void edit(const QString& key, const QJsonValue& value);
  // The line under the form: a refusal, or what was set besides.
  void say(const QString& message, bool error);
  void refreshNozzles();
  void assignNozzles(const QJsonArray& nozzles);
  void scheduleLogPlaces();
  void logPlaces();

  DocumentHost& m_host;
  PrintKeyTable m_keys;
  QString m_owner;
  QString m_occurrence; // the owner's path (setOwner)
  QString m_plate; // a print plate's id (setPlate); empty for an owner
  bool m_build = false; // the one print of a design without plates (setPlate)
  QString m_name;
  NozzleAssignments* m_nozzles = nullptr;
  SettingsForm* m_form = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_close = nullptr;
  QString m_loggedPlaces;
};

} // namespace mitcad
