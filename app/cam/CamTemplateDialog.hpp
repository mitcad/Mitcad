// SPDX-License-Identifier: MIT
#pragma once

// Insert Template… (idea C1, docs/cam.md "Templates"): the user's CAM
// templates, and for the one chosen what inserting it does, as the
// cam_template_plan query says: per template tool the machine's same tool,
// else a choice (make the template's tool as it is, the default; use one of
// the machine's tools, its differences and warnings shown; leave its
// operations out), and per operation what it picks on this part. Accepted,
// templateId() and answers() are what cam_template_insert takes.

#include <functional>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

class QComboBox;
class QLabel;
class QPlainTextEdit;
class QPushButton;
class QTableWidget;

namespace mitcad {

class CamTemplateDialog : public QDialog {
  Q_OBJECT

public:
  struct Host {
    // A model query; throws std::exception when refused.
    std::function<QJsonObject(const QJsonObject&)> query;
    // A model command (cam_template_delete); false when refused (said).
    std::function<bool(const QJsonObject&)> command;
    // The design's length unit: how a machine's tool differs from the
    // template's is shown in it (mitcad#6644), and why an operation's Hole
    // Selection cannot be used (mitcad#6650).
    QString lengthUnit;
    // The open project's folder; its templates come before the user's
    // (mitcad#7226).
    QString projectFolder;
  };

  // `setup`: the setup the operations go into (operation templates), or 0
  // for a whole setup's template made a new setup.
  CamTemplateDialog(Host host, int setup, QWidget* parent = nullptr);

  QString templateId() const { return m_id; }
  // The library it is in: `user` or `project`.
  QString templateLibrary() const { return m_library; }
  QString templateName() const;
  // cam_template_insert's `tools`: one answer per template tool the
  // machine has not got the same of.
  QJsonArray answers() const;

protected:
  // The tools' columns follow their table's width (mitcad#6657).
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void list();
  // The chosen row's template: m_id and m_library.
  void choose();
  void plan();
  // `query` or a command about the library's templates, the project named.
  QJsonObject inProject(QJsonObject asked) const;
  void fillTools();
  // The two tools' columns as wide as their texts, but no wider than leaves
  // the Notes a readable width (mitcad#6657).
  void fitToolColumns();
  void fillOperations();
  // The G-code the template brings in as it was typed, to be read first.
  void fillCode();
  void deleteTemplate();

  Host m_host;
  int m_setup;
  QString m_id;
  QString m_library;
  QJsonArray m_templates;
  // The library's template files that could not be read, told under every plan.
  QString m_problems;
  QJsonObject m_plan;
  QComboBox* m_choose = nullptr;
  QLabel* m_about = nullptr;
  QTableWidget* m_tools = nullptr;
  QTableWidget* m_operations = nullptr;
  QLabel* m_codeLabel = nullptr;
  QPlainTextEdit* m_code = nullptr;
  QLabel* m_summary = nullptr;
  void addSummary(const QString& text);
  QPushButton* m_insert = nullptr;
  QPushButton* m_delete = nullptr;
  bool m_filling = false;
  bool m_fittingToolColumns = false;
  // A column of the tools was dragged: it stays until the next plan.
  bool m_toolColumnsByHand = false;
};

} // namespace mitcad
