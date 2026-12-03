// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonObject>
#include <QString>
#include <QWidget>

class QVBoxLayout;

namespace mitcad {

class DocumentHost;
class ParameterForm;

// The Published Parameters card (mitcad#2203, GitHub mitcad/Mitcad#547;
// app/COMMANDS.md "Favorite Parameters"; Favorite Parameters until
// mitcad#2691, whose ★ publishes a parameter on the design's form, and so
// still in the code's names): the published parameters' values changed
// without opening the Parameters window. The content of a left panel of its
// own (MainWindow::addFavoriteParametersCard and
// dockFavoriteParametersPanel, browser/MainWindowFavoriteParameters.cpp),
// shown by MANAGE › Parameters › Published Parameters.
//
// It is the design's form (mitcad#2691, docs/ui-conventions.md "A parameter
// form"): the form panel (forms/ParameterForm) in its compact form, built
// from the model's `form` query, so that the card shows what the Form tab
// shows (the sections, the labels, the choices' labels, a check box, a
// spin box or a slider by the parameter's widget, the help, the reset
// button, the rules' warnings) and no second presentation of its own. An
// edit sends one `configure` (one undo step); a refusal is the form's error
// notice and the value stays as the model has it. Without published
// parameters it says how to publish them and offers Open Parameters….
//
// Logged for UI tests: "Favorite parameters card: <formLog>"
// (forms::formLog) or "Favorite parameters card: none" when it changes; the
// form's own lines under the name "Favorite parameters" ("Favorite
// parameters <name> at x,y", "Favorite parameters <name> slider handle at
// x,y", "Favorite parameters <name> at the handle: 1300 mm", "Favorite
// parameters sent: <command>", "Favorite parameters notice: <text>"), in
// the main window's coordinates; "Favorite parameters open at x,y" (Open
// Parameters… of the empty card); "Favorite parameter <name> set: <value>
// = <the model's value>" and "Favorite parameter <name> refused: <value>:
// <why>" for each edit.
class FavoriteParametersCard : public QWidget {
  Q_OBJECT

public:
  explicit FavoriteParametersCard(DocumentHost& host, QWidget* parent = nullptr);

  // Reads the form again (after any change of the design). Only while the
  // card is shown; a hidden card reads it when it shows.
  void refresh();
  void logLayout();
  // The rows' height as laid out (the panel's content height).
  int contentHeight() const;
  // The form it shows (for the window's logs and tests).
  ParameterForm* form() const { return m_form; }

signals:
  // Open Parameters… (the empty card) or the header's button.
  void openParametersRequested();
  // The rows changed (the panel follows their height).
  void contentChanged();

protected:
  void showEvent(QShowEvent* event) override;

private:
  // An edit of the form: one `configure` (or a row's
  // `apply_configuration`), refused while the design cannot change.
  void run(const QJsonObject& command);

  DocumentHost& m_host;
  QVBoxLayout* m_layout = nullptr;
  QWidget* m_empty = nullptr;
  QWidget* m_openButton = nullptr;
  ParameterForm* m_form = nullptr;
  QString m_loggedState;
  QString m_logged;
  bool m_stale = true; // the model changed while the card was hidden
};

} // namespace mitcad
