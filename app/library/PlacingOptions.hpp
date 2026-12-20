// SPDX-License-Identifier: MIT
#pragma once

// The options of a configurable component on Place Component's card
// (mitcad#2778; app/COMMANDS.md, "Component libraries"): the placing step
// shows them, so that they can still change before Place, with the preview
// following each change (MainWindowComponentOptions.cpp).
//
// - A design with a form (mitcad#2691): the library design's form, compact
//   as the card's width asks (ParameterForm::setCompact), with its rows'
//   drop-down or the row a closed table's options chose, its sections and
//   the rules' warnings, as Insert from Library shows it (`form` with
//   `library` and `values`, componentform::LibraryEdit). An edit is tried in
//   the form; a refusal is said under the Row drop-down and the values go
//   back.
// - Else a table's choosers (OptionChooser, `library_configure`): an open
//   table's options or a closed table's rows.
//
// The picker's choice is where they start, so choosing in the picker stays
// optional. config() and parameters() are insert_component's (and
// mount_preview's) `library.config` and `parameters`. Logged: "Placing
// options form of <component>", the form's "Parameter form …" lines and
// places, "Placing options tried: <values> (<row>)", "Placing options
// refused: <why>", the choosers' "Placing options …" lines.

#include <QJsonObject>
#include <QList>
#include <QString>
#include <QTimer>
#include <QWidget>

#include "ComponentForm.hpp"
#include "PartOptions.hpp"

class QShowEvent;

namespace mitcad {

class OptionChooser;
class ParameterForm;

class PlacingOptions : public QWidget {
  Q_OBJECT

public:
  // Where the options start: the picker's choice.
  struct Start {
    // insert_component's `library`: {"id", "url", "rev", "component",
    // "config"}.
    QJsonObject library;
    // A design's form as the picker left it: the row chosen on it and the
    // values tried (componentform::LibraryEdit's).
    QString formConfig;
    QJsonObject formValues;
    // The component's table as library_show gives it, with its
    // `standards`; and an open table's options chosen (`parameters`).
    QJsonObject table;
    QJsonObject parameters;
  };

  // `formQuery` runs the model's `form` query and `libraryRun` the library
  // commands (`library_configure`); a failure as {"error": {"message"}}.
  PlacingOptions(JsonRunner formQuery, JsonRunner libraryRun, const Start& start, QWidget* parent = nullptr);

  // Whether there is anything to choose (a form, or a table of options or
  // of more than one row); else the card shows no options.
  bool hasOptions() const { return m_form != nullptr || m_chooser != nullptr; }
  // The design's form, null for the choosers (the card lines its own
  // inputs up with it, mitcad#5567).
  ParameterForm* form() const { return m_form; }
  // insert_component's `library.config`: the row the values match, else
  // the row chosen; empty for none.
  QString config() const;
  // insert_component's `parameters`: the form's values as constant
  // expressions of their fields, or an open table's options.
  QJsonObject parameters() const;
  // "Width = 2, Depth = 1 (no row)" for the log.
  QString summary() const;
  // OK is coming: a field typed in and confirmed at once is taken first.
  // True when that changed the options.
  bool takeEdits();

signals:
  // The options changed: the preview follows.
  void changed();

protected:
  void showEvent(QShowEvent* event) override;

private:
  // The form's edits, taken in order (out of the control's own handling).
  void takePending();
  void placesLater();

  JsonRunner m_formQuery;
  QString m_component; // "<library>/<component>" for the log
  ParameterForm* m_form = nullptr;
  componentform::LibraryEdit m_edit;
  QJsonObject m_formAnswer; // the form shown
  QList<QJsonObject> m_pending;
  OptionChooser* m_chooser = nullptr;
  QTimer m_placesTimer;
};

} // namespace mitcad
