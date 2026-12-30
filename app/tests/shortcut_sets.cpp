// SPDX-License-Identifier: MIT
// Named shortcut sets (mitcad#7316, GitHub mitcad/Mitcad#2006). The names: a
// blank one, one taken in other letters, the built-in set's, the next free
// one. Keys that MitCad did not save itself (from before the sets, an
// import, settings sync): the user's sets stay as they are. A command's
// former id in a set. The keys an organization locks: the same with every
// set. Then the Keyboard Shortcuts window on four commands: the reported
// switching between two sets and MitCad Default, one set with a cleared key
// and a key sequence, each time with the actions' keys and tooltips, the
// hints and the Keyboard and Mouse Overview read right after OK, and again
// as after a restart; edits cancelled; a change of MitCad Default, which is
// asked a name for; names refused; a conflict in a set that is not shown;
// a default key that gives way in one set only. The window staying open
// (mitcad#7828): Apply and Cancel after it, and another window's save.
#include "UnitTests.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ShortcutDialog.hpp"
#include "framework/ShortcutSets.hpp"
#include "view/ShortcutOverview.hpp"

#include <cstdio>
#include <functional>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QKeySequence>
#include <QKeySequenceEdit>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QMap>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTimer>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QVariant>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "shortcut_sets.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandDef;
using mitcad::CommandRegistry;
using mitcad::ShortcutDialog;
using mitcad::ShortcutOverrides;
using mitcad::ShortcutSetNameProblem;
using mitcad::ShortcutSets;
using mitcad::ShortcutsFrom;

using Keys = QList<QKeySequence>;

QString text(const char* value) { return QString::fromLatin1(value); }

QKeySequence keys(const char* value) { return QKeySequence(text(value), QKeySequence::PortableText); }

const QString kLine = QStringLiteral("x.line");
const QString kExtrude = QStringLiteral("solid.extrude");
const QString kFit = QStringLiteral("x.fit");
const QString kFull = QStringLiteral("x.full");
const QString kDefault = QStringLiteral("MitCad Default");

// The settings of the test's own, as the registry reads and writes the
// application's default ones.
struct OwnSettings {
  QTemporaryDir directory;
  QString organization = QCoreApplication::organizationName();
  QString application = QCoreApplication::applicationName();
  QSettings::Format format = QSettings::defaultFormat();
  OwnSettings() {
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadShortcutSetsTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadShortcutSetsTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  ~OwnSettings() {
    QCoreApplication::setOrganizationName(organization);
    QCoreApplication::setApplicationName(application);
    QSettings::setDefaultFormat(format);
  }
  OwnSettings(const OwnSettings&) = delete;
  OwnSettings& operator=(const OwnSettings&) = delete;
};

QMap<QString, QVariant> allSettings() {
  const QSettings settings;
  QMap<QString, QVariant> all;
  const QStringList names = settings.allKeys();
  for (const QString& key : names) all.insert(key, settings.value(key));
  return all;
}

void save(const char* key, const char* value) {
  QSettings settings;
  settings.setValue(text(key), text(value));
}

ShortcutSets savedSets() { return ShortcutSets::load(QSettings()); }

CommandDef command(const QString& id, const char* name, const QKeySequence& key, bool yields = false) {
  CommandDef def;
  def.id = id;
  def.name = text(name);
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Model;
  def.shortcut = key;
  def.defaultKeyYields = yields;
  def.icon = QStringLiteral("extrude");
  return def;
}

// The window's four commands: Line has no key by default, Extrude E, Fit F6
// and Full Screen F11, which gives way to a key of the user's.
struct Commands {
  CommandRegistry registry;
  QWidget owner;
  Commands() {
    registry.add(command(kLine, "Line", QKeySequence()));
    registry.add(command(kExtrude, "Extrude", keys("E")));
    registry.add(command(kFit, "Fit", keys("F6")));
    registry.add(command(kFull, "Full Screen", keys("F11"), true));
  }
  void start() {
    registry.createActions(&owner, [](const QString&) {});
  }
  // A command's keys, the same in its action, its tooltip, its hint and the
  // Keyboard and Mouse Overview.
  bool has(const QString& id, const char* key) const {
    const Keys wanted = *key == '\0' ? Keys() : Keys{keys(key)};
    const QString native = wanted.isEmpty() ? QString() : wanted.front().toString(QKeySequence::NativeText);
    const QAction* action = registry.action(id);
    const QString name = registry.find(id)->name;
    const QString hint = wanted.isEmpty() ? name : QStringLiteral("%1 (%2)").arg(name, native);
    QString shown;
    const auto groups = mitcad::commandShortcutGroups(registry, [](const QString&) { return QStringLiteral("Keys"); });
    for (const auto& group : groups) {
      for (const auto& row : group.rows) {
        if (row.id == id) shown = row.keys;
      }
    }
    const bool same = action->shortcuts() == wanted && action->toolTip() == hint &&
                      registry.shortcutHint(id) == hint && registry.effectiveShortcuts(id) == wanted && shown == native;
    if (!same) {
      std::fprintf(stderr, "  %s: wanted '%s', action '%s', tooltip '%s', hint '%s', overview '%s'\n", qPrintable(id),
                   key, qPrintable(QKeySequence::listToString(action->shortcuts())), qPrintable(action->toolTip()),
                   qPrintable(registry.shortcutHint(id)), qPrintable(shown));
    }
    return same;
  }
  bool hasAll(const char* line, const char* extrude, const char* fit, const char* full) const {
    const bool lineSame = has(kLine, line);
    const bool extrudeSame = has(kExtrude, extrude);
    const bool fitSame = has(kFit, fit);
    return has(kFull, full) && lineSame && extrudeSame && fitSame;
  }
};

// The events until `done`, 5 s at most.
bool wait(const std::function<bool()>& done) {
  QElapsedTimer clock;
  clock.start();
  while (!done()) {
    if (clock.elapsed() > 5000) return false;
    QApplication::processEvents(QEventLoop::AllEvents, 10);
  }
  return true;
}

// `act` on the next modal dialog that opens (the name asked for, a
// message); true once it has.
class Answer {
public:
  explicit Answer(std::function<void(QDialog&)> act) : m_act(std::move(act)) {
    m_timer.setInterval(1);
    QObject::connect(&m_timer, &QTimer::timeout, &m_timer, [this] {
      auto* dialog = qobject_cast<QDialog*>(QApplication::activeModalWidget());
      if (dialog == nullptr) return;
      m_timer.stop();
      m_act(*dialog);
      m_given = true;
    });
    m_timer.start();
  }
  bool given() {
    return wait([this] { return m_given; });
  }

private:
  std::function<void(QDialog&)> m_act;
  QTimer m_timer;
  bool m_given = false;
};

// The Keyboard Shortcuts window, driven as its user does.
struct Driven {
  ShortcutDialog dialog;
  QComboBox* chooser;
  QTreeWidget* tree;
  QPushButton* apply;
  explicit Driven(Commands& window)
      : dialog(window.registry, [](const QString& key) { return key; }),
        chooser(dialog.findChild<QComboBox*>(QStringLiteral("shortcutSetChooser"))),
        tree(dialog.findChild<QTreeWidget*>(QStringLiteral("shortcutTree"))),
        apply(dialog.findChild<QPushButton*>(QStringLiteral("shortcutApply"))) {
    dialog.show();
    QApplication::processEvents();
  }
  QString shown() const { return chooser->currentText(); }
  QStringList names() const {
    QStringList all;
    for (int i = 0; i < chooser->count(); ++i) all.append(chooser->itemText(i));
    return all;
  }
  void show(const QString& name) { chooser->setCurrentIndex(chooser->findText(name)); }
  QTreeWidgetItem* row(const QString& id) const {
    for (int i = 0; i < tree->topLevelItemCount(); ++i) {
      if (tree->topLevelItem(i)->data(0, Qt::UserRole).toString() == id) return tree->topLevelItem(i);
    }
    return nullptr;
  }
  QString keyOf(const QString& id) const { return row(id)->text(2); }
  // A double-click on the row, the key pressed, the pause after it.
  void record(const QString& id, const char* key) {
    tree->setCurrentItem(row(id));
    emit tree->itemDoubleClicked(row(id), 2);
    auto* recorder = qobject_cast<QKeySequenceEdit*>(tree->itemWidget(row(id), 2));
    CHECK(recorder != nullptr);
    if (recorder == nullptr) return;
    recorder->setKeySequence(keys(key));
    emit recorder->editingFinished();
  }
  // The row's menu: Clear Shortcut.
  void clear(const QString& id) {
    tree->setCurrentItem(row(id));
    tree->actions().at(0)->trigger();
  }
  void saveAs(const QString& name) {
    Answer answer([&name](QDialog& asked) {
      asked.findChild<QLineEdit*>(QStringLiteral("shortcutSetName"))->setText(name);
      asked.findChild<QPushButton*>(QStringLiteral("shortcutSetNameSave"))->click();
    });
    dialog.findChild<QPushButton*>(QStringLiteral("shortcutSetSaveAs"))->click();
    CHECK(answer.given());
    CHECK(shown() == name);
  }
  bool ok() {
    dialog.accept();
    return dialog.result() == QDialog::Accepted && !dialog.isVisible();
  }
};

// The set chosen, then OK.
void use(Commands& window, const QString& name) {
  Driven shortcuts(window);
  shortcuts.show(name);
  CHECK(shortcuts.shown() == name);
  CHECK(shortcuts.ok());
}

void nameTests() {
  const QStringList taken{text("Travel"), text("Custom")};
  CHECK(mitcad::shortcutSetNameProblem(text("  "), taken) == ShortcutSetNameProblem::Blank);
  CHECK(mitcad::shortcutSetNameProblem(text(" travel "), taken) == ShortcutSetNameProblem::Taken);
  CHECK(mitcad::shortcutSetNameProblem(text("mitcad  default"), taken) == ShortcutSetNameProblem::Taken);
  CHECK(mitcad::shortcutSetNameProblem(text("Travel 2"), taken) == ShortcutSetNameProblem::None);
  CHECK(mitcad::freeShortcutSetName(text("Laptop"), taken) == text("Laptop"));
  CHECK(mitcad::freeShortcutSetName(text("Custom"), taken) == text("Custom 2"));
  CHECK(mitcad::freeShortcutSetName(text("Custom 2"), taken + QStringList{text("Custom 2")}) == text("Custom 3"));
}

// Keys that MitCad did not save itself.
void followTests() {
  const QString line = text("shortcuts/x.line");
  const QString fit = text("shortcuts/x.fit");
  const auto none = [](const QString&) { return false; };
  // A clean install has no set, and an import is its first.
  ShortcutSets sets;
  CHECK(!sets.follow({}, ShortcutsFrom::Settings, none));
  CHECK(sets.all().isEmpty() && sets.selected().isEmpty());
  CHECK(sets.follow({{line, text("G")}}, ShortcutsFrom::Import, none));
  CHECK(sets.selected() == text("Imported") && sets.keys(text("Imported")).value(line) == text("G"));
  CHECK(!sets.follow({{line, text("G")}}, ShortcutsFrom::Settings, none));
  // Synced keys: a set that follows the profile until it is changed here.
  CHECK(sets.follow({{line, text("L")}}, ShortcutsFrom::Sync, none));
  CHECK(sets.selected() == text("Synced"));
  CHECK(sets.follow({{line, text("M")}, {fit, QString()}}, ShortcutsFrom::Sync, none));
  CHECK(sets.names() == (QStringList{text("Imported"), text("Synced")}));
  CHECK(sets.keys(text("Synced")) == (ShortcutOverrides{{line, text("M")}, {fit, QString()}}));
  sets.put(text("Synced"), {{line, text("K")}});
  sets.setActive({{line, text("K")}});
  CHECK(sets.follow({{line, text("N")}}, ShortcutsFrom::Sync, none));
  CHECK(sets.selected() == text("Synced 2"));
  CHECK(sets.keys(text("Synced")).value(line) == text("K") && sets.keys(text("Imported")).value(line) == text("G"));
  // The keys of a set there is: that set. No changed key: MitCad Default.
  CHECK(sets.follow({{line, text("G")}}, ShortcutsFrom::Import, none));
  CHECK(sets.selected() == text("Imported") && sets.all().size() == 3);
  CHECK(sets.follow({}, ShortcutsFrom::Sync, none));
  CHECK(sets.selected().isEmpty() && sets.all().size() == 3);
  // A key the organization sets is no change of the user's keys.
  const auto fitLocked = [&fit](const QString& key) { return key == fit; };
  CHECK(sets.follow({{fit, text("F9")}}, ShortcutsFrom::Sync, fitLocked));
  CHECK(sets.selected().isEmpty() && sets.all().size() == 3);
  // Saved and read back whole.
  OwnSettings own;
  {
    QSettings settings;
    sets.save(settings);
  }
  const ShortcutSets read = savedSets();
  CHECK(read.names() == sets.names() && read.selected() == sets.selected());
  CHECK(read.keys(text("Synced 2")) == sets.keys(text("Synced 2")));
}

// The keys changed before there were sets are the set Custom from the first
// start on; without any MitCad Default is in use and nothing is saved.
void upgradeTests() {
  OwnSettings own;
  {
    Commands window;
    window.start();
    CHECK(allSettings().isEmpty());
    Driven shortcuts(window);
    CHECK(shortcuts.names() == QStringList{kDefault} && shortcuts.shown() == kDefault);
  }
  save("shortcuts/x.line", "G, L");
  save("shortcuts.model/x.fit", "");
  const QMap<QString, QVariant> before = allSettings();
  Commands window;
  window.start();
  CHECK(window.hasAll("G, L", "E", "", "F11"));
  CHECK(savedSets().selected() == text("Custom"));
  for (auto it = before.cbegin(); it != before.cend(); ++it) CHECK(QSettings().value(it.key()) == it.value());
  use(window, kDefault);
  CHECK(window.hasAll("", "E", "F6", "F11"));
  use(window, text("Custom"));
  CHECK(window.hasAll("G, L", "E", "", "F11"));
}

// A command renamed since a set was saved.
void formerIdTests() {
  OwnSettings own;
  {
    ShortcutSets sets;
    sets.put(text("Travel"), {{text("shortcuts/x.old_line"), text("G, L")}});
    sets.setActive({});
    QSettings settings;
    sets.save(settings);
  }
  Commands window;
  window.registry.alias(text("x.old_line"), kLine);
  window.start();
  use(window, text("Travel"));
  CHECK(window.has(kLine, "G, L"));
}

// A → MitCad Default → B → A, as reported: the same command with another
// key, a cleared key and a key sequence.
void switchTests() {
  OwnSettings own;
  {
    Commands window;
    window.start();
    {
      Driven shortcuts(window);
      shortcuts.saveAs(text("Desk"));
      shortcuts.record(kLine, "G, L");
      shortcuts.clear(kFit);
      // B from MitCad Default, not from A's keys.
      shortcuts.show(kDefault);
      CHECK(shortcuts.keyOf(kFit) == keys("F6").toString(QKeySequence::NativeText));
      shortcuts.saveAs(text("Travel"));
      shortcuts.record(kLine, "Shift+L");
      shortcuts.record(kFit, "F7");
      shortcuts.show(text("Desk"));
      CHECK(shortcuts.keyOf(kLine) == keys("G, L").toString(QKeySequence::NativeText));
      CHECK(shortcuts.keyOf(kFit).isEmpty());
      // Nothing works before OK.
      CHECK(window.hasAll("", "E", "F6", "F11"));
      CHECK(shortcuts.ok());
    }
    CHECK(window.hasAll("G, L", "E", "", "F11"));
    use(window, kDefault);
    CHECK(window.hasAll("", "E", "F6", "F11"));
    CHECK(savedSets().names() == (QStringList{text("Desk"), text("Travel")}));
    use(window, text("Travel"));
    CHECK(window.hasAll("Shift+L", "E", "F7", "F11"));
    use(window, text("Desk"));
    CHECK(window.hasAll("G, L", "E", "", "F11"));
  }
  // The next start.
  Commands window;
  window.start();
  CHECK(window.hasAll("G, L", "E", "", "F11"));
  Driven shortcuts(window);
  CHECK(shortcuts.shown() == text("Desk"));
  CHECK(shortcuts.names() == (QStringList{kDefault, text("Desk"), text("Travel")}));
  shortcuts.dialog.reject();
}

// Desk (Line G, L) in use and Travel (Line Shift+L) saved.
void saveTwoSets(Commands& window) {
  Driven shortcuts(window);
  shortcuts.saveAs(text("Travel"));
  shortcuts.record(kLine, "Shift+L");
  shortcuts.show(kDefault);
  shortcuts.saveAs(text("Desk"));
  shortcuts.record(kLine, "G, L");
  CHECK(shortcuts.ok());
  CHECK(window.hasAll("G, L", "E", "F6", "F11"));
}

// Cancel after edits in two sets, a new set and a switch: nothing saved,
// the same keys work. One set changed: the other as it was.
void cancelTests() {
  OwnSettings own;
  Commands window;
  window.start();
  saveTwoSets(window);
  const QMap<QString, QVariant> before = allSettings();
  {
    Driven shortcuts(window);
    shortcuts.record(kFit, "F8");
    shortcuts.show(text("Travel"));
    shortcuts.clear(kExtrude);
    shortcuts.saveAs(text("Third"));
    shortcuts.show(kDefault);
    shortcuts.dialog.reject();
  }
  CHECK(allSettings() == before);
  CHECK(window.hasAll("G, L", "E", "F6", "F11"));
  {
    Driven shortcuts(window);
    CHECK(shortcuts.names() == (QStringList{kDefault, text("Travel"), text("Desk")}));
    CHECK(shortcuts.shown() == text("Desk"));
    // Edits in Travel wait there while Desk is shown and used.
    shortcuts.show(text("Travel"));
    shortcuts.record(kFit, "F8");
    shortcuts.show(text("Desk"));
    CHECK(shortcuts.keyOf(kFit) == keys("F6").toString(QKeySequence::NativeText));
    CHECK(shortcuts.ok());
  }
  CHECK(window.hasAll("G, L", "E", "F6", "F11"));
  CHECK(savedSets().keys(text("Desk")) == (ShortcutOverrides{{text("shortcuts/x.line"), text("G, L")}}));
  CHECK(savedSets().keys(text("Travel")) ==
        (ShortcutOverrides{{text("shortcuts/x.line"), text("Shift+L")}, {text("shortcuts/x.fit"), text("F8")}}));
}

// A key given in MitCad Default: the name of a copy is asked for. Cancelled,
// nothing has changed; saved, the copy has the key.
void builtInTests() {
  OwnSettings own;
  Commands window;
  window.start();
  Driven shortcuts(window);
  CHECK(!shortcuts.dialog.findChild<QPushButton*>(QStringLiteral("shortcutSetSaveAs"))->toolTip().isEmpty());
  {
    Answer cancel([](QDialog& asked) {
      CHECK(!asked.findChild<QLabel*>(QStringLiteral("shortcutSetNameReason"))->text().isEmpty());
      asked.reject();
    });
    shortcuts.record(kLine, "L");
    CHECK(cancel.given());
    QApplication::processEvents();
  }
  CHECK(shortcuts.shown() == kDefault && shortcuts.names() == QStringList{kDefault});
  CHECK(shortcuts.keyOf(kLine).isEmpty());
  {
    Answer accept([](QDialog& asked) {
      CHECK(asked.findChild<QLineEdit*>(QStringLiteral("shortcutSetName"))->text() == text("Custom"));
      asked.findChild<QPushButton*>(QStringLiteral("shortcutSetNameSave"))->click();
    });
    shortcuts.record(kLine, "L");
    CHECK(accept.given());
  }
  CHECK(wait([&shortcuts] { return shortcuts.keyOf(kLine) == text("L"); }));
  CHECK(shortcuts.shown() == text("Custom"));
  CHECK(shortcuts.tree->currentItem() == shortcuts.row(kLine));
  shortcuts.show(kDefault);
  CHECK(shortcuts.keyOf(kLine).isEmpty());
  // The key a command has already is no change.
  shortcuts.record(kExtrude, "E");
  QApplication::processEvents();
  CHECK(QApplication::activeModalWidget() == nullptr && shortcuts.shown() == kDefault);
  shortcuts.show(text("Custom"));
  CHECK(shortcuts.ok());
  CHECK(window.hasAll("L", "E", "F6", "F11"));
}

// Save As… keeps Save off for a name that is taken or blank.
void takenNameTests() {
  OwnSettings own;
  Commands window;
  window.start();
  saveTwoSets(window);
  Driven shortcuts(window);
  Answer answer([](QDialog& asked) {
    auto* name = asked.findChild<QLineEdit*>(QStringLiteral("shortcutSetName"));
    auto* why = asked.findChild<QLabel*>(QStringLiteral("shortcutSetNameMessage"));
    auto* accept = asked.findChild<QPushButton*>(QStringLiteral("shortcutSetNameSave"));
    CHECK(name->text() == text("Desk 2") && accept->isEnabled() && why->text().isEmpty());
    for (const char* refused : {"travel", " Desk ", "MitCad Default", "", "  "}) {
      name->setText(text(refused));
      CHECK(!accept->isEnabled() && !why->text().isEmpty());
      accept->click();
      CHECK(asked.isVisible());
    }
    asked.reject();
  });
  shortcuts.dialog.findChild<QPushButton*>(QStringLiteral("shortcutSetSaveAs"))->click();
  CHECK(answer.given());
  CHECK(shortcuts.names() == (QStringList{kDefault, text("Travel"), text("Desk")}));
}

// E for Line clashes with Extrude in Travel, left for Desk: OK shows Travel
// and Line's row, and saves nothing until it is put right.
void conflictTests() {
  OwnSettings own;
  Commands window;
  window.start();
  saveTwoSets(window);
  const QMap<QString, QVariant> before = allSettings();
  Driven shortcuts(window);
  shortcuts.record(kFit, "F8");
  shortcuts.show(text("Travel"));
  shortcuts.record(kLine, "E");
  shortcuts.show(text("Desk"));
  Answer read([](QDialog& asked) {
    auto* box = qobject_cast<QMessageBox*>(&asked);
    CHECK(box != nullptr && box->text().contains(text("Travel")) && box->text().contains(text("Extrude")) &&
          box->text().contains(text("Line")));
    asked.accept();
  });
  CHECK(!shortcuts.ok());
  CHECK(read.given());
  CHECK(shortcuts.dialog.isVisible() && shortcuts.shown() == text("Travel"));
  CHECK(shortcuts.tree->currentItem() == shortcuts.row(kLine));
  CHECK(allSettings() == before);
  CHECK(window.hasAll("G, L", "E", "F6", "F11"));
  shortcuts.record(kLine, "Shift+K");
  shortcuts.show(text("Desk"));
  CHECK(shortcuts.keyOf(kFit) == keys("F8").toString(QKeySequence::NativeText));
  CHECK(shortcuts.ok());
  CHECK(window.hasAll("G, L", "E", "F8", "F11"));
  use(window, text("Travel"));
  CHECK(window.hasAll("Shift+K", "E", "F6", "F11"));
}

// F11 for Line in one set: Full Screen gives way there, is not saved as a
// cleared key, and has F11 in the others.
void yieldTests() {
  OwnSettings own;
  Commands window;
  window.start();
  saveTwoSets(window);
  {
    Driven shortcuts(window);
    shortcuts.clear(kFull);
    shortcuts.record(kLine, "F11");
    CHECK(shortcuts.ok());
  }
  // Cleared by the user: a key of the set, also once F11 is free again.
  CHECK(savedSets().keys(text("Desk")).contains(text("shortcuts/x.full")));
  {
    ShortcutSets sets = window.registry.shortcutSets();
    sets.put(text("Yields"), {{text("shortcuts/x.line"), text("F11")}});
    sets.select(text("Yields"));
    window.registry.setShortcutSets(sets);
  }
  CHECK(window.hasAll("F11", "E", "F6", ""));
  {
    Driven shortcuts(window);
    CHECK(shortcuts.keyOf(kFull).isEmpty());
    shortcuts.record(kFit, "F8");
    CHECK(shortcuts.ok());
  }
  CHECK(savedSets().keys(text("Yields")) ==
        (ShortcutOverrides{{text("shortcuts/x.line"), text("F11")}, {text("shortcuts/x.fit"), text("F8")}}));
  use(window, text("Travel"));
  CHECK(window.hasAll("Shift+L", "E", "F6", "F11"));
  use(window, text("Yields"));
  CHECK(window.hasAll("F11", "E", "F8", ""));
}

// Fit locked at F9 by the organization: F9 with each set, its row cannot be
// changed, and the sets keep their own key for it.
void lockTests() {
  OwnSettings own;
  Commands window;
  window.start();
  saveTwoSets(window);
  {
    Driven shortcuts(window);
    shortcuts.record(kFit, "F8");
    CHECK(shortcuts.ok());
  }
  QStringList locks{text("shortcuts/x.fit")};
  window.registry.setShortcutLocks([&locks](const QString& key) { return locks.contains(key); });
  save("shortcuts/x.fit", "F9");
  window.registry.reloadShortcuts(ShortcutsFrom::Sync);
  CHECK(savedSets().selected() == text("Desk") && savedSets().all().size() == 2);
  CHECK(window.hasAll("G, L", "E", "F9", "F11"));
  {
    Driven shortcuts(window);
    shortcuts.tree->setCurrentItem(shortcuts.row(kFit));
    CHECK(!shortcuts.tree->actions().at(0)->isEnabled());
    CHECK(shortcuts.row(kFit)->toolTip(2).contains(text("organization")));
    emit shortcuts.tree->itemDoubleClicked(shortcuts.row(kFit), 2);
    CHECK(shortcuts.tree->itemWidget(shortcuts.row(kFit), 2) == nullptr);
    shortcuts.record(kLine, "G, M");
    CHECK(shortcuts.ok());
  }
  CHECK(window.hasAll("G, M", "E", "F9", "F11"));
  CHECK(savedSets().keys(text("Desk")).value(text("shortcuts/x.fit")) == text("F8"));
  use(window, kDefault);
  CHECK(window.hasAll("", "E", "F9", "F11"));
  use(window, text("Travel"));
  CHECK(window.hasAll("Shift+L", "E", "F9", "F11"));
  // Without the lock Desk has its own key again.
  locks.clear();
  use(window, text("Desk"));
  CHECK(window.hasAll("G, M", "E", "F8", "F11"));
  // Locked while the window is open, with another key given there and not
  // saved: the organization's.
  Driven shortcuts(window);
  shortcuts.record(kFit, "F7");
  CHECK(shortcuts.apply->isEnabled());
  locks = QStringList{text("shortcuts/x.fit")};
  save("shortcuts/x.fit", "F9");
  window.registry.reloadShortcuts(ShortcutsFrom::Sync);
  CHECK(shortcuts.keyOf(kFit).startsWith(text("F9")) && shortcuts.keyOf(kFit).contains(text("locked")));
  CHECK(!shortcuts.apply->isEnabled());
}

// Apply saves and stays open where it was; a conflict saves nothing; Cancel
// takes back what came after the last save only (mitcad#7828).
void applyTests() {
  OwnSettings own;
  Commands window;
  window.start();
  saveTwoSets(window);
  Driven shortcuts(window);
  CHECK(!shortcuts.apply->isEnabled());
  shortcuts.record(kFit, "F8");
  shortcuts.record(kLine, "E");
  CHECK(shortcuts.apply->isEnabled());
  Answer read([](QDialog& asked) { asked.accept(); });
  shortcuts.apply->click();
  CHECK(read.given());
  CHECK(shortcuts.dialog.isVisible());
  CHECK(window.hasAll("G, L", "E", "F6", "F11"));
  shortcuts.record(kLine, "Shift+K");
  shortcuts.tree->setCurrentItem(shortcuts.row(kExtrude));
  shortcuts.apply->click();
  CHECK(shortcuts.dialog.isVisible() && !shortcuts.apply->isEnabled());
  CHECK(shortcuts.shown() == text("Desk") && shortcuts.tree->currentItem() == shortcuts.row(kExtrude));
  CHECK(window.hasAll("Shift+K", "E", "F8", "F11"));
  const QMap<QString, QVariant> applied = allSettings();
  shortcuts.clear(kExtrude);
  CHECK(shortcuts.apply->isEnabled());
  shortcuts.dialog.reject();
  CHECK(allSettings() == applied);
  CHECK(window.hasAll("Shift+K", "E", "F8", "F11"));
}

// Two design windows, each with its registry, Keyboard Shortcuts open in one
// while the other saves (mitcad#7828): what is not changed here follows, a
// key changed in both is asked about, and with nothing changed here the set
// put to use there is shown.
void anotherWindowTests() {
  OwnSettings own;
  Commands window;
  window.start();
  saveTwoSets(window);
  Commands other;
  other.start();
  Driven shortcuts(window);
  shortcuts.record(kFit, "F8");
  // What the other window's shortcutsSaved() does here.
  const auto savedThere = [&window, &other](const QString& id, const char* key) {
    {
      Driven there(other);
      there.record(id, key);
      CHECK(there.ok());
    }
    window.registry.reloadShortcuts();
  };
  savedThere(kLine, "G, M");
  CHECK(shortcuts.keyOf(kLine) == keys("G, M").toString(QKeySequence::NativeText));
  CHECK(shortcuts.keyOf(kFit) == keys("F8").toString(QKeySequence::NativeText));
  shortcuts.apply->click();
  CHECK(window.hasAll("G, M", "E", "F8", "F11"));
  // The same command in both.
  shortcuts.record(kLine, "Shift+K");
  savedThere(kLine, "Shift+J");
  CHECK(shortcuts.keyOf(kLine) == keys("Shift+K").toString(QKeySequence::NativeText));
  const auto answered = [&shortcuts](QMessageBox::StandardButton button) {
    Answer answer([button](QDialog& asked) {
      auto* box = qobject_cast<QMessageBox*>(&asked);
      CHECK(box != nullptr && box->text().contains(text("Line")) && !box->text().contains(text("Fit")));
      if (box != nullptr) box->button(button)->click();
    });
    shortcuts.apply->click();
    CHECK(answer.given());
  };
  answered(QMessageBox::No);
  CHECK(savedSets().keys(text("Desk")).value(text("shortcuts/x.line")) == text("Shift+J"));
  CHECK(shortcuts.dialog.isVisible() && shortcuts.apply->isEnabled());
  answered(QMessageBox::Yes);
  CHECK(window.hasAll("Shift+K", "E", "F8", "F11"));
  CHECK(!shortcuts.apply->isEnabled());
  use(other, text("Travel"));
  window.registry.reloadShortcuts();
  CHECK(shortcuts.shown() == text("Travel"));
  CHECK(shortcuts.keyOf(kLine) == keys("Shift+L").toString(QKeySequence::NativeText));
}

} // namespace

int shortcutSetTests() {
  failures = 0;
  nameTests();
  followTests();
  upgradeTests();
  formerIdTests();
  switchTests();
  cancelTests();
  builtInTests();
  takenNameTests();
  conflictTests();
  yieldTests();
  lockTests();
  applyTests();
  anotherWindowTests();
  return failures;
}
MITCAD_UNIT_TEST(shortcutSetTests);
