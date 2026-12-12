// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QDialog>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QVector>

class QCheckBox;
class QComboBox;
class QDialogButtonBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QRadioButton;

namespace mitcad {

// What Replace Component (mitcad#2640) replaces and offers.
struct ReplaceComponentSetup {
  // The occurrence picked: its path from the root ("O1/O4") and its name
  // (Bracket:1), its component's name and how many occurrences place it.
  QString occurrence;
  QString occurrenceName;
  QString component;
  int occurrences = 1;
  // The other components of the design that may replace it: uid and name.
  QVector<QPair<QString, QString>> components;
  // The folder relative paths are relative to (the design file's).
  QString base;
  // Asks for a design, STEP, IGES or board file (fileFilter()); empty when
  // none was chosen.
  std::function<QString()> chooseFile;
  // Asks how a STEP or IGES file's assembly comes in, as Import asks
  // (mitcad#4113): "components" or "base", an empty string when the file
  // has no assembly to ask about, nothing when the question was canceled.
  std::function<std::optional<QString>(const QString&)> chooseStructure;
  // Asks for a library part: {"library": insert_component's library (with
  // its row's `config`), "link": bool, "name": the part's name and, for an
  // open table, "parameters": its options as insert_component takes them
  // (mitcad#2677)}; empty when none was chosen.
  std::function<QJsonObject()> chooseLibrary;
};

// Replace Component (mitcad#2640), from a component's context menu or the
// Assemble group: the component of an occurrence, in all its places or in
// that one, replaced by a design file (linked or copied), a STEP or IGES
// file (copied, as Import brings it in) or a circuit board's .kicad_pcb
// (linked, as Insert Board links it; mitcad#4113), a library part or
// another component of the design. The design shows the replacement while the
// dialog is open: the dialog keeps a command checkpoint (`begin_command`)
// and runs `replace_component` on it for each choice, taking the previous
// one back first (`restore_command`), and lists what became of each joint,
// constraint and bound length on the old component's geometry (kept by
// name, kept by place, or left broken and marked). OK keeps the last one
// (one undo step, `Replace Bracket with Bracket_v2`), Cancel takes it back.
// A replacement the model refuses shows its reason and disables OK.
class ReplaceComponentDialog : public QDialog {
  Q_OBJECT

public:
  // Runs a model command and shows the model as it is afterwards (the
  // host's runModelCommand); false when the model refused it.
  using Run = std::function<bool(const QJsonObject&, QJsonObject*)>;
  // Why the model refused the last command, in the user's language.
  using LastError = std::function<QString()>;
  ReplaceComponentDialog(Run run, LastError lastError, ReplaceComponentSetup setup, QWidget* parent = nullptr);
  ~ReplaceComponentDialog() override;

  // The command of the choices made; empty while no replacement is chosen.
  QJsonObject command() const;
  // The model's answer to it, once OK kept it.
  QJsonObject result() const { return m_result; }
  // A mounted component's replacement without a mount setup (mitcad#4374,
  // the answer's `mount_setup_needed`): OK keeps the preview and hands its
  // command checkpoint here, for the mount setup that replaces again with
  // the picks (`mount_setup`) or takes it back; empty otherwise.
  QString pendingToken() const { return m_pendingToken; }

  void accept() override;
  void reject() override;

  // Browse…'s file filters (mitcad#4113): one for every file it takes,
  // then one each for MitCad designs, STEP files, IGES files and circuit
  // boards, each extension in lower and upper case.
  static QString fileFilter();

private:
  void preview();
  void takeBack();
  void release();
  // The replacement as the log names it: the file's name or the component's.
  QString replacementLabel() const;
  // The command of the choices made without the replacement's name.
  QJsonObject choice() const;
  // The name the replacement was inserted with when it took the replaced
  // component's name instead (the model's `inserted_name`, mitcad#3130)
  // for the current choice; empty when there is none to offer.
  QString offeredName() const;
  // The Name row: the resulting name and the choice of the replacement's.
  void showName(const QString& resulting);
  // Linked to the file as the file allows (mitcad#4113): off and disabled
  // for a STEP or IGES file (a copy), on and disabled for a board (always
  // linked), the user's choice for a design.
  void showLink();
  // How the STEP or IGES file at `path` comes in, asked once per path
  // (setup.chooseStructure); false when the question was canceled.
  bool askStructure(const QString& path);

  Run m_run;
  LastError m_lastError;
  ReplaceComponentSetup m_setup;
  QString m_token;
  bool m_replaced = false;
  // The preview's replacement needs its mount setup (mitcad#4374), and the
  // checkpoint OK handed over then.
  bool m_setupNeeded = false;
  QString m_pendingToken;
  QJsonObject m_result;
  QRadioButton* m_fromFile = nullptr;
  QLineEdit* m_path = nullptr;
  QPushButton* m_browse = nullptr;
  QCheckBox* m_link = nullptr;
  // Linked to the file as the user set it for a design file.
  bool m_linkWanted = true;
  // How a STEP assembly comes in ("components", "base", or empty: the
  // model's default) and the path it was asked for.
  QString m_structure;
  QString m_structureFor;
  QRadioButton* m_fromLibrary = nullptr;
  QLabel* m_libraryName = nullptr;
  QPushButton* m_chooseLibrary = nullptr;
  // The library part chosen (see ReplaceComponentSetup::chooseLibrary).
  QJsonObject m_library;
  QRadioButton* m_fromComponent = nullptr;
  QComboBox* m_components = nullptr;
  QRadioButton* m_all = nullptr;
  QRadioButton* m_one = nullptr;
  // The name the replacement has with the choices made, and the choice to
  // give it its own name where it would keep the replaced one's (All
  // occurrences of a file or library part of the same kind, mitcad#3130).
  QLabel* m_name = nullptr;
  QCheckBox* m_useName = nullptr;
  // The model's `inserted_name` and the choice (without the name) it was
  // reported for.
  QString m_insertedName;
  QJsonObject m_namedFor;
  QLabel* m_details = nullptr;
  QDialogButtonBox* m_buttons = nullptr;
};

} // namespace mitcad
