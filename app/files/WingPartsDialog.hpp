// SPDX-License-Identifier: MIT
#pragma once

// Solid › Create › Wing Parts… (mitcad#7785;
// app/command-notes/wing-structure-parts.md, "Wing Parts"): the dialog. What a
// Wing Structure's bodies are made of and cut from, as the query
// `wing_production` tells it: a line for each part with its mark, the sheets
// and the bars they come from, and the weight. Export writes the files of
// all of them into a folder; one that is there already is written over only
// after a warning. Without a folder Export is off and a hint asks for one.
// Nest… lays the flat ones out on sheets. The list is read again whenever the
// dialog opens or another structure is chosen: nothing of it is kept. The
// window (files/MainWindowWingParts.cpp) reads and writes; the
// unit test wing_parts_dialog puts its own answers in.
//
// Logged for the UI tests: "Wing Parts listed: <parts> parts, <sheets>
// sheets, <stock> stock, <left out> left out", "Wing Parts part: <mark>,
// <stock>, <file>", "Wing Parts exported: <files> files, <stale> stale",
// "Wing Parts not exported: <why>", "Wing Parts nested: <words>".

#include <functional>

#include <QDialog>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>

class QComboBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QTableWidget;

namespace mitcad {

// What the dialog asks of its window. Each that can fail gives false with
// the reason in words in `error`, empty when it was canceled.
struct WingPartsHost {
  // The parts of a structure (`wing_production`).
  std::function<bool(const QString& structure, QJsonObject& answer, QString& error)> read;
  // Writes them (`export_wing_production`) into a folder, over the files that
  // are there only with `replace`.
  std::function<bool(const QString& structure, const QString& folder, bool replace, QJsonObject& answer,
                     QString& error)>
      write;
  // Whether these files may be written over: they are lost then.
  std::function<bool(const QStringList& files)> mayReplace;
  // The folder chosen in the system's dialog; empty when canceled.
  std::function<QString(const QString& start)> chooseFolder;
  // Asks for the sheets and nests the flat parts; `done`: what was made, in
  // words. Unset: the design cannot be changed now, `nestRefusal` says why.
  std::function<bool(const QString& structure, QString& done, QString& error)> nest;
  QString nestRefusal;
  // A mass in kg as the window shows masses.
  std::function<QString(double kilograms)> mass;
  // The design's length unit.
  QString unit;
};

class WingPartsDialog : public QDialog {
  Q_OBJECT

public:
  // `structures`: uid and name of the design's Wing Structures; `chosen`: the
  // one shown first.
  WingPartsDialog(const QList<QPair<QString, QString>>& structures, const QString& chosen, const QString& folder,
                  WingPartsHost host, QWidget* parent = nullptr);

  // Where files were written, empty when none were.
  QString exportedFolder() const { return m_exported; }
  // The first files' names for the warning, and how many more there are.
  static QString filesText(const QStringList& files);

  // For the tests: Export and Nest… as their buttons do them.
  void exportParts();
  void nestParts();
  QString message() const;

private:
  QString structure() const;
  // The folder typed or chosen; empty when there is none.
  QString chosenFolder() const;
  void refresh();
  void fillParts();
  void fillStock();
  // Export on or off, with the reason, and the hint that asks for the folder.
  void updateExport();
  // Of the files the parts get, those that are in the folder.
  QStringList filesThere(const QString& folder) const;
  void say(const QString& text, bool error);
  QString length(double millimetres) const;
  QString stockText(const QString& form, const QString& size) const;

  WingPartsHost m_host;
  QJsonObject m_parts; // the answer shown
  QString m_exported;
  bool m_asksFolder = false; // the message is the hint that asks for the folder
  QComboBox* m_structures = nullptr;
  QTableWidget* m_list = nullptr;
  QLabel* m_total = nullptr;
  QTableWidget* m_stock = nullptr;
  QLabel* m_leftOut = nullptr;
  QLineEdit* m_folder = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_nest = nullptr;
  QPushButton* m_export = nullptr;
};

} // namespace mitcad
