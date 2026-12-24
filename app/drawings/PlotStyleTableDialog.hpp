// SPDX-License-Identifier: MIT
#pragma once

// Plot Style Tables… (mitcad#5328, app/COMMANDS.md "2D drafting: the Plot
// Style Table editor"): a drawing's plot style tables edited. On top the
// table (the drawing's own and MitCad's) and New Table…; left its styles,
// a color-dependent table's by their colors, a named table's by name, with
// Add Style…, Rename… and Delete Style; right the chosen style's settings.
// In a narrow window the styles stand above the settings. Each change is
// one model command and one undo step; Save As… writes the table's file.
//
// Logged for the UI tests: "Plot style table shown: <table>, color|named,
// <n> style(s), the drawing's|MitCad's", "Plot style shown: <style>: color
// …, screening …, line type …, line weight …, end …, join …, fill …" and
// "Plot style table saved: <file>".

#include <functional>

#include <QDialog>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

class QCheckBox;
class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QListWidget;
class QPushButton;
class QSpinBox;
class QSplitter;

namespace mitcad::drawings {

// What the dialog asks of the drawing it edits.
struct PlotStyleHost {
  // `drafting_plot_setup`'s answer for the drawing, with the table named
  // whole (`table`) when it is not empty; empty when it cannot be read.
  std::function<QJsonObject(const QString& table)> setup;
  // Runs `drafting_plot_style_table` with these fields on the drawing;
  // false with why, in words, when it was refused (empty when cancelled).
  std::function<bool(const QJsonObject& fields, QJsonObject* result, QString* error)> run;
};

// The names of the fixed line types a plot style can have, by their numbers
// in a table (0 to 30, core/drafting's FIXED_LINETYPES), in the interface
// language.
QStringList plotStyleLinetypeNames();

class PlotStyleTableDialog : public QDialog {
  Q_OBJECT
public:
  // Opens on `table`, or on the first table when it is empty or not there.
  PlotStyleTableDialog(PlotStyleHost host, const QString& table, QWidget* parent = nullptr);

  // The table shown, by file name.
  QString tableName() const { return m_name; }
  // Runs `create` for a new table and shows it; false with why.
  bool createTable(const QString& name, const QString& kind, QString* error);
  // A named table's style added, or the chosen one renamed; a refusal is
  // said in the message line.
  bool addStyle(const QString& name);
  bool renameStyle(const QString& name);

  // Takes the values typed before the dialog closes, whichever way.
  void done(int result) override;

protected:
  void resizeEvent(QResizeEvent* event) override;

private:
  QWidget* buildStyles();
  QWidget* buildSettings();
  QComboBox* choice(QFormLayout* form, const QString& name, const QString& label, const QString& key,
                    const QString& tip);
  QCheckBox* check(QFormLayout* form, const QString& name, const QString& label, const QString& key,
                   const QString& tip);
  QSpinBox* number(QFormLayout* form, const QString& name, const QString& label, const QString& tip, int most);
  // Reads the drawing's tables and `table` again and shows them.
  void load(const QString& table);
  void showStyles();
  void showStyle();
  void fillColors(const QString& color);
  void fillLineweights(const QJsonValue& weight);
  void chooseColor(int index);
  void chooseLineweight(int index);
  // The chosen style, and what names it in an edit.
  QJsonObject chosenStyle() const;
  QJsonValue styleKey() const;
  // One `edit` of the table shown; the message line says a refusal, and the
  // fields show the table as it is.
  bool edit(const QJsonObject& change);
  void setValue(const QString& key, const QJsonValue& value);
  // The typed fields' values taken where they differ from the table's;
  // false when one was refused.
  bool commitTyped();
  void newTable();
  void askNewStyle();
  void askStyleName();
  void deleteStyle();
  void saveAs();
  void showMessage(const QString& text, bool error);

  PlotStyleHost m_host;
  QString m_name;
  QJsonObject m_table;
  bool m_builtin = false;
  bool m_colorDrawing = true;
  bool m_loading = false; // fields being filled from the table
  bool m_running = false; // a command running: its events change nothing
  bool m_leaving = false; // another style chosen, the last one's values being taken
  int m_row = -1;
  QStringList m_listed;
  QString m_loggedTable;
  QString m_loggedStyle;

  QComboBox* m_tables = nullptr;
  QLabel* m_note = nullptr;
  QLineEdit* m_tableDescription = nullptr;
  QSplitter* m_split = nullptr;
  QListWidget* m_styles = nullptr;
  QPushButton* m_add = nullptr;
  QPushButton* m_rename = nullptr;
  QPushButton* m_delete = nullptr;
  QLineEdit* m_description = nullptr;
  QComboBox* m_color = nullptr;
  QCheckBox* m_dither = nullptr;
  QCheckBox* m_grayscale = nullptr;
  QSpinBox* m_pen = nullptr;
  QSpinBox* m_virtualPen = nullptr;
  QSpinBox* m_screening = nullptr;
  QComboBox* m_linetype = nullptr;
  QCheckBox* m_adaptive = nullptr;
  QComboBox* m_lineweight = nullptr;
  QComboBox* m_lineEnd = nullptr;
  QComboBox* m_lineJoin = nullptr;
  QComboBox* m_fill = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_save = nullptr;
};

} // namespace mitcad::drawings
