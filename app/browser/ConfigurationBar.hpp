// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVector>
#include <QWidget>

#include "ConfigurationsData.hpp"

class QComboBox;
class QGridLayout;
class QLabel;
class QLineEdit;
class QSlider;

namespace mitcad {

class DocumentHost;
class ParameterForm;

// The Configuration bar (mitcad#807; docs/configurations.md, "Active
// configuration"): the options of the design's configuration chosen without
// opening the Configurations window. Since mitcad#1020 it is the content of
// a left panel of its own (MainWindow::addConfigurationCard,
// dockConfigurationPanel: Projects, Configuration, Browser from the top),
// shown while the bar is present (presenceChanged); the AppKit frontend
// presents the same widget (MainWindow::refreshNativeWindow).
// The rows (docs/ui-conventions.md, Configurations; the owner, 29 November
// 2026, forms::RowChoice): an open table's as the Preset chooser (Custom
// for a combination of no preset), a closed table's (Only these rows) as
// the Row chooser (No row for none) only where its options do not choose
// the row (the `configure` query's `rows_by_options`); where they do, the
// row they chose is shown under the choosers, read-only (its designation,
// else its name). Then a chooser per option in
// choice order: a combo for a list, a field and a slider for a range (a
// field alone when a bound is missing or the option is free), the value
// alone for a By Formula option (`driven`). The choosers offer only the
// allowed values now (the `configure` query); a choice is the `configure`
// command, a row `apply_configuration`, each one undo step, and the
// automatic adjustments (the cascade's moves) are shown in a notice under
// the choosers (and in the status bar). Hidden while the design has no
// options and no rows.
//
// One card, not two (the owner, 29 November 2026): when the design has a
// form (published parameters, the `form` query), the bar shows that form
// first, compact (ParameterForm: its sections, its Preset or Row
// drop-down or the row shown, its notice), in place of the rows' chooser
// and of the choosers of the options it has; the options not on the form
// keep their choosers under it. The window hides the Published
// Parameters card meanwhile (formShownChanged). An edit of the form is one
// `configure` (or `apply_configuration`), one undo step. Without a form
// the bar is as above.
//
// Logged for UI tests: "Configuration bar: Color = White (Black | White);
// Length = 1200 mm (300 mm … 1000 mm, step 10 mm); row none" when it
// changes; the places "Configuration bar row at x,y", "Configuration bar
// <option> at x,y" (its combo or field) and "Configuration bar <option>
// slider at x,y" in the main window's coordinates; "Configuration chosen:
// Color = Black", "Configuration moves: <the notice>", "Configuration
// refused: <why>", "Configuration bar row label: Preset" (or Row) and
// "Configuration bar rows: preset|row|shown <the row shown>|none" when
// they change; "Configuration bar form: shown|none" and the form panel's
// own lines under the name "Configuration form" ("Configuration form:
// <formLog>", "Configuration form rows: …", "Configuration form sent: …",
// "Configuration form notice: …", "Configuration form <name> at x,y").
class ConfigurationBar : public QWidget {
  Q_OBJECT

public:
  explicit ConfigurationBar(DocumentHost& host, QWidget* parent = nullptr);

  // Reads the model's options again (after any change of the design).
  void refresh();
  void logLayout();
  // Whether the design has options or rows: the bar shows them, and the
  // panel that holds it is shown (presenceChanged).
  bool isPresent() const { return m_present; }
  // Whether it shows the design's form (above).
  bool showsForm() const { return m_withForm; }
  ParameterForm* form() const { return m_form; }
  // In a panel whose header already reads "Configuration" (mitcad#1020:
  // the Floating card, the Docked dock, the AppKit card): the rows'
  // chooser's label is what it chooses, Preset or Row, instead of the
  // bar's own bold title (the panel is the Configuration).
  void setHeaderTitled(bool titled);

signals:
  // The design gained or lost its options and rows: the bar's panel is
  // shown or hidden with it.
  void presenceChanged(bool present);
  // It began or stopped showing the design's form: the Published
  // Parameters card is hidden while it shows it.
  void formShownChanged(bool shown);

private:
  struct Chooser {
    QString option;
    QComboBox* combo = nullptr;
    QLineEdit* field = nullptr;
    QSlider* slider = nullptr;
    QLabel* label = nullptr; // a By Formula option's value
    int steps = 0;           // the slider's steps over the allowed range
  };

  void rebuild();
  void showValues();
  // The rows' chooser and its label, or the row shown (above).
  void showRows();
  // A value chosen for an option, and a row chosen: the commands, run once
  // the widget's own handling is over and no job computes the model.
  void choose(const QString& option, const QJsonValue& value, const QString& shown);
  void chooseRow(const QString& row);
  void run(const QJsonObject& command, const QString& what);
  // An edit of the form: the command, its result in the form's notice.
  void runForm(const QJsonObject& command);
  // Whether the form shows the option (its field chooses it).
  bool onForm(const QString& option) const;
  void showNotice(const QString& text, bool error);
  double sliderValue(const Chooser& chooser, int position) const;
  int sliderPosition(const Chooser& chooser, double value) const;

  DocumentHost& m_host;
  QGridLayout* m_grid = nullptr;
  QLabel* m_title = nullptr;
  ParameterForm* m_form = nullptr;
  QComboBox* m_row = nullptr;
  QLabel* m_shownRow = nullptr; // the row a closed table's options chose
  QLabel* m_notice = nullptr;
  QVector<Chooser> m_choosers;
  QVector<QWidget*> m_owned; // the choosers' widgets, replaced by rebuild
  configurations::Table m_table;
  configurations::Report m_report;
  QString m_structure; // what the widgets were built for
  QString m_loggedState;
  QString m_logged;
  QString m_loggedLabel;
  QString m_loggedRows;
  bool m_titled = false;
  bool m_withForm = false;
  bool m_present = false;
};

} // namespace mitcad
