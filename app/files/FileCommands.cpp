// SPDX-License-Identifier: MIT
#include "FileCommands.hpp"

#include <QCoreApplication>
#include <QKeySequence>

namespace mitcad {
namespace {

// The file's texts in the context FileCommands, where lupdate records them
// too (mitcad#1473).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(FileCommands)
};

} // namespace

std::vector<CommandDef> fileDocumentCommands(const FileCommandRuns& runs) {
  const auto def = [](const char* id, const QString& name, const char* icon, const QString& tooltip,
                      const QKeySequence& shortcut, const std::function<void()>& run) {
    CommandDef d;
    d.id = QString::fromLatin1(id);
    d.name = name;
    d.icon = QString::fromLatin1(icon);
    d.tooltip = tooltip;
    d.shortcut = shortcut;
    d.kind = CommandDef::Kind::Action;
    d.mode = CommandDef::Mode::Any;
    // As the menu's actions were: also while a command's panel is open
    // (Save then saves the design as the panel left it, or says why not).
    d.duringCommands = true;
    d.run = run;
    return d;
  };
  std::vector<CommandDef> commands;
  CommandDef open = def("file.open", Text::tr("Open…"), "open",
                        Text::tr("Opens a design from this computer, a project, MitCad Cloud or a git address"),
                        QKeySequence(QKeySequence::Open), runs.open);
  // Its places (mitcad#2628): This computer, Projects, MitCad Cloud and a
  // git address, with Read-only.
  open.keywords = {QStringLiteral("load"),   QStringLiteral("file"),  QStringLiteral("document"),
                   QStringLiteral("design"), QStringLiteral("git"),   QStringLiteral("clone"),
                   QStringLiteral("mitcad cloud")};
  commands.push_back(open);
  CommandDef close = def("file.close", Text::tr("Close"), "close",
                         Text::tr("Closes the design and starts an untitled one"),
                         QKeySequence(Qt::CTRL | Qt::Key_W), runs.close);
  close.keywords = {QStringLiteral("file"), QStringLiteral("document"), QStringLiteral("design")};
  commands.push_back(close);
  CommandDef save = def("file.save", Text::tr("Save"), "save",
                        Text::tr("Writes the design to its file; an untitled one asks for a name"),
                        QKeySequence(QKeySequence::Save), runs.save);
  save.keywords = {QStringLiteral("write"), QStringLiteral("store"), QStringLiteral("file")};
  save.enabled = runs.saveEnabled;
  save.disabledReason = [] { return Text::tr("no unsaved changes"); };
  commands.push_back(save);
  // QKeySequence::SaveAs has no key on Windows.
  CommandDef saveAs = def("file.save_as", Text::tr("Save As…"), "save-as",
                          Text::tr("Saves the design in another file, a project or MitCad Cloud"),
                          QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_S), runs.saveAs);
  saveAs.keywords = {QStringLiteral("copy"),    QStringLiteral("write"),        QStringLiteral("rename"),
                     QStringLiteral("file"),    QStringLiteral("project"),      QStringLiteral("mitcad cloud"),
                     QStringLiteral("folder")};
  commands.push_back(saveAs);
  // No ellipsis: its question is a confirmation, not an input (mitcad#6256).
  CommandDef revert = def("file.revert", Text::tr("Revert"), "revert",
                          Text::tr("Drops the unsaved changes and opens the design as last saved"), QKeySequence(),
                          runs.revert);
  revert.keywords = {QStringLiteral("discard"),    QStringLiteral("unsaved changes"), QStringLiteral("last saved"),
                     QStringLiteral("reload"),     QStringLiteral("restore"),         QStringLiteral("undo all"),
                     QStringLiteral("file")};
  revert.enabled = [state = runs.revertState] { return state().available(); };
  revert.disabledReason = [state = runs.revertState] {
    const RevertState now = state();
    return now.inPlace     ? Text::tr("finish Edit in Place first")
           : now.readOnly  ? Text::tr("the design is open read-only")
           : !now.hasFile  ? Text::tr("the design has not been saved yet")
           : !now.modified ? Text::tr("no unsaved changes")
                           : QString();
  };
  commands.push_back(revert);
  // macOS names it Quit MitCad in the application menu (QuitRole, set
  // where the File menu is made).
  CommandDef exit = def("file.exit", Text::tr("Exit"), "exit",
                        Text::tr("Ends MitCad, asking about unsaved changes first"),
                        QKeySequence(QKeySequence::Quit), runs.exit);
  exit.keywords = {QStringLiteral("quit"), QStringLiteral("close"), QStringLiteral("end")};
  commands.push_back(exit);
  return commands;
}

} // namespace mitcad
