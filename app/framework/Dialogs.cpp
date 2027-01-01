// SPDX-License-Identifier: MIT
#include "Dialogs.hpp"
#include "HangWatchdog.hpp"
#include "MenuSort.hpp"
#include "ModelMessages.hpp"
#include "../agent/PrivateMark.hpp"
#include "../mcp/LogRing.hpp"

#include <optional>
#include <utility>

#include <QAbstractItemView>
#include <QCompleter>
#include <QCoreApplication>
#include <QDialog>
#include <QDir>
#include <QEvent>
#include <QEventLoop>
#include <QFileDialog>
#include <QFileSystemModel>
#include <QInputDialog>
#include <QItemSelectionModel>
#include <QKeyEvent>
#include <QLineEdit>
#include <QList>
#include <QListView>
#include <QtLogging>
#include <QPointer>
#include <QProgressDialog>
#include <QTimer>
#include <QVariant>
#include <QUrl>
#include <QMenu>
#include <QWidget>
#include <QtGlobal>
#ifdef MITCAD_MACOS_NATIVE_UI
#include "../platform/NativeDialogs.hpp"
#endif

namespace mitcad {

bool systemFileDialog(const QDialog* dialog) {
#ifdef Q_OS_WIN
  const auto* file = qobject_cast<const QFileDialog*>(dialog);
  return file != nullptr && !file->testOption(QFileDialog::DontUseNativeDialog) &&
         !QCoreApplication::testAttribute(Qt::AA_DontUseNativeDialogs);
#else
  Q_UNUSED(dialog);
  return false;
#endif
}

int execDialog(QDialog* dialog) {
  std::optional<HangWatchdog::UiStep> step;
  if (systemFileDialog(dialog)) {
    step.emplace(QLatin1String(kSystemFileDialogStep));
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    if (auto* file = qobject_cast<QFileDialog*>(dialog)) {
      return execNativeFileDialog(file);
    }
    return execNativeDialog(dialog);
  }
#endif
  return dialog->exec();
}

namespace {

// Qt's own file dialog selects, in its list, each existing file or folder
// a name passes through while it is typed ("/home", then "/home/me/parts",
// then the file) and does not always drop the earlier one again (seen:
// the dialog's own folder, typed on the way to a file in it, stayed
// selected with the file). Enter or Open takes the selected entries
// before the typed name: with a folder selected, the dialog went into it
// and cleared the name instead of opening the file. mitcad#498 makes a
// dialog start in the folder of the file opened last, so typing a path in
// it hit this. So the selection is kept to the typed name: after each edit
// of the name, and when Enter is pressed in it, a selection holding any
// entry other than the name itself is cleared (with nothing selected, the
// dialog takes the typed name). A quoted list of multiple names stays selected;
// a single typed path is kept even when the dialog permits multiple files.
class TypedNameKeeper : public QObject {
public:
  explicit TypedNameKeeper(QFileDialog* dialog) : QObject(dialog), m_dialog(dialog) {
    dialog->installEventFilter(this);
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_dialog && event->type() == QEvent::Show && m_edit == nullptr) {
      attach();
    } else if ((watched == m_edit || watched == m_popup) && event->type() == QEvent::KeyPress) {
      const int key = static_cast<QKeyEvent*>(event)->key();
      if (key == Qt::Key_Return || key == Qt::Key_Enter) {
        keepTypedName();
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void attach() {
    m_edit = m_dialog->findChild<QLineEdit*>(QStringLiteral("fileNameEdit"));
    m_list = m_dialog->findChild<QListView*>(QStringLiteral("listView"));
    if (m_edit == nullptr || m_list == nullptr) {
      return;
    }
    // Enter reaches the name field, or the completer's list while it is
    // open (which hands it on to the field past the field's filters).
    m_edit->installEventFilter(this);
    if (QCompleter* completer = m_edit->completer(); completer != nullptr && completer->popup() != nullptr) {
      m_popup = completer->popup();
      m_popup->installEventFilter(this);
    }
    // After each edit, once the dialog's own selection update has run (so
    // that Open clicked with the mouse takes the typed name too).
    QObject::connect(m_edit, &QLineEdit::textEdited, this,
                     [this] { QTimer::singleShot(0, this, [this] { keepTypedName(); }); });
  }

  void keepTypedName() {
    if (m_edit == nullptr || m_list == nullptr) {
      return;
    }
    const QString text = m_edit->text().trimmed();
    QItemSelectionModel* selection = m_list->selectionModel();
    if (text.isEmpty() || text.contains(QLatin1Char('"')) || selection == nullptr) {
      return;
    }
    const QString typed = QDir::cleanPath(QDir(m_dialog->directory().absolutePath()).absoluteFilePath(text));
    QStringList stale;
    const QModelIndexList rows = selection->selectedRows();
    for (const QModelIndex& row : rows) {
      const QString path = QDir::cleanPath(row.data(QFileSystemModel::FilePathRole).toString());
      if (path != typed) {
        stale.append(path);
      }
    }
    if (stale.isEmpty()) {
      return;
    }
    // The whole selection goes: a selection left behind would be written
    // into the name field as its bare file name while the field has no
    // focus, and the typed name is what the dialog takes when none is.
    const QString kept = QStringLiteral("Typed name kept in %1: deselected ").arg(m_dialog->windowTitle());
    const QString paths = stale.join(QStringLiteral(" | "));
    if (agent::privateFromAgents(m_dialog)) {
      mcp::logWithheld(kept, paths); // a comment's image (mitcad#6274)
    } else {
      qInfo().noquote() << kept + paths;
    }
    selection->clearSelection();
  }

  QFileDialog* m_dialog;
  QPointer<QLineEdit> m_edit;
  QPointer<QListView> m_list;
  QPointer<QAbstractItemView> m_popup;
};

} // namespace

void prepareFileDialog(QFileDialog* dialog) {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    // Qt's Cocoa helper has no selected files before show().
    // Keep those values in the widget presenter used by our AppKit panel.
    dialog->setOption(QFileDialog::DontUseNativeDialog);
  }
#endif
  // Qt's own dialog (not a native one): a typed name is what opens.
  static const char* const kKept = "mitcadTypedNameKept";
  if (!dialog->property(kKept).toBool()) {
    dialog->setProperty(kKept, true);
    new TypedNameKeeper(dialog);
  }
}

void showDialog(QWidget* widget) {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive() && qobject_cast<QFileDialog*>(widget) == nullptr) {
    showNativeWidget(widget);
    return;
  }
#endif
  widget->show();
}

void openDialog(QDialog* dialog) {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    // As QDialog::open: window modal, no result yet. The AppKit presenter
    // hangs a window-modal presenter from its window as a sheet.
    dialog->setWindowModality(Qt::WindowModal);
    dialog->setResult(0);
    showNativeWidget(dialog);
    return;
  }
#endif
  dialog->open();
}

void waitDialogUntil(const std::function<bool()>& completed) {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    waitNativeUntil(completed);
    return;
  }
#endif
  QEventLoop loop;
  QTimer timer;
  timer.setInterval(25);
  QObject::connect(&timer, &QTimer::timeout, &loop, [&] { if (completed()) { loop.quit(); } });
  timer.start();
  if (!completed()) { loop.exec(); }
}

#ifdef MITCAD_MACOS_NATIVE_UI
namespace {
class NativeProgressPresentation final : public QObject {
public:
  explicit NativeProgressPresentation(QProgressDialog* source) : QObject(source), m_source(source) {
    source->setProperty("nativePresentAsSheet", true);
    source->setAttribute(Qt::WA_DontShowOnScreen, true);
    source->setAttribute(Qt::WA_ShowWithoutActivating, true);
    source->setWindowModality(Qt::NonModal);
    source->installEventFilter(this);
  }
protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_source && event->type() == QEvent::Show && !m_queued) {
      m_queued = true;
      QTimer::singleShot(0, this, [this] {
        m_queued = false;
        if (m_source != nullptr && m_source->isVisible()) { showDialog(m_source); }
      });
    }
    return QObject::eventFilter(watched, event);
  }
private:
  QPointer<QProgressDialog> m_source;
  bool m_queued = false;
};
} // namespace
#endif

void prepareProgressDialog(QProgressDialog* dialog) {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive() && dialog != nullptr && !dialog->property("nativePresentAsSheet").toBool()) {
    new NativeProgressPresentation(dialog);
  }
#else
  Q_UNUSED(dialog);
#endif
}

namespace {

// The menus execMenu shows now, the innermost last (mitcad#3341).
QList<QPointer<QMenu>>& shownMenus() {
  static QList<QPointer<QMenu>> menus;
  return menus;
}

constexpr const char* kMenuReleased = "mitcadMenuReleased";

using WidgetChain = QList<QPointer<QWidget>>;

// The menus whose execMenu has not returned yet (mitcad#6568): of each the
// widgets it was shown for, its parent up to the window, as they were when
// it opened (releaseMenusOf takes the menu off them).
QList<const WidgetChain*>& runningMenus() {
  static QList<const WidgetChain*> running;
  return running;
}

// The closed windows that wait for those menus (deleteAfterMenus).
WidgetChain& waitingWindows() {
  static WidgetChain windows;
  return windows;
}

// Whether `window` or a widget in it, a window of its own included, is one
// a running menu was shown for.
bool heldByMenu(const QWidget* window) {
  for (const WidgetChain* chain : std::as_const(runningMenus())) {
    for (const QPointer<QWidget>& shownFor : *chain) {
      for (const QWidget* up = shownFor.data(); up != nullptr; up = up->parentWidget()) {
        if (up == window) return true;
      }
    }
  }
  return false;
}

// One execMenu, from before its menu opens until it returns.
class RunningMenu {
public:
  explicit RunningMenu(const QMenu* menu) {
    for (QWidget* up = menu->parentWidget(); up != nullptr; up = up->parentWidget()) m_chain.append(up);
    runningMenus().append(&m_chain);
  }
  ~RunningMenu() {
    runningMenus().removeOne(&m_chain);
    const WidgetChain waiting = std::exchange(waitingWindows(), WidgetChain());
    for (const QPointer<QWidget>& window : waiting) {
      if (window) deleteAfterMenus(window.data());
    }
  }
  RunningMenu(const RunningMenu&) = delete;
  RunningMenu& operator=(const RunningMenu&) = delete;

private:
  WidgetChain m_chain;
};

QAction* presentMenu(QMenu* menu, const QPoint& position) {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    for (QWidget* parent = menu->parentWidget(); parent != nullptr; parent = parent->parentWidget()) {
      const QVariant anchor = parent->property("nativeMenuPosition");
      if (anchor.isValid()) return execNativeMenu(menu, anchor.toPoint());
      if (parent->isWindow()) break;
    }
    return execNativeMenu(menu, position);
  }
#endif
  return menu->exec(position);
}

} // namespace

QAction* execMenu(QMenu* menu, const QPoint& position) {
  if (menu == nullptr) return nullptr;
  const RunningMenu running(menu);
  const QPointer<QMenu> shown = menu;
  menu->setProperty(kMenuReleased, QVariant());
  shownMenus().append(shown);
  // Sort menus (mitcad#3260, mitcad#3498): a sortable menu (the view's,
  // the browser's and the timeline's context menus) is shown as a sorted
  // copy with the same actions, since its own entries are often connected
  // to the menu itself; both are released together (releaseMenusOf), the
  // menu with the entries it owns.
  const QPointer<QMenu> sorted = sortedMenuToShow(menu);
  if (sorted) {
    sorted->setProperty(kMenuReleased, QVariant());
    shownMenus().append(sorted);
    qDebug().noquote() << QStringLiteral("Menu sorted %1: %2")
                              .arg(menu->objectName().isEmpty() ? QStringLiteral("context menu") : menu->objectName(),
                                   menuSortLog(sorted));
  }
  QAction* chosen = presentMenu(sorted ? sorted.data() : menu, position);
  QMenu* copy = sorted.data();
  shownMenus().removeIf([menu, copy](const QPointer<QMenu>& entry) {
    return entry.isNull() || entry.data() == menu || (copy != nullptr && entry.data() == copy);
  });
  if (sorted) sorted->deleteLater();
  if (!shown || shown->property(kMenuReleased).toBool()) return nullptr;
  return chosen;
}

void releaseMenusOf(QWidget* owner, const QString& why, bool ownerGoes) {
  if (owner == nullptr) return;
  // A copy: closing a menu can end another one's loop. The innermost first.
  const QList<QPointer<QMenu>> menus = shownMenus();
  for (auto it = menus.crbegin(); it != menus.crend(); ++it) {
    QMenu* menu = it->data();
    // One closed with the Start page's design still belongs to the window,
    // which may go before the menu's loop has ended.
    const bool released = menu != nullptr && menu->property(kMenuReleased).toBool();
    if (menu == nullptr || (released && !ownerGoes)) continue;
    bool owned = false;
    for (QWidget* up = menu->parentWidget(); up != nullptr && !owned; up = up->parentWidget()) owned = up == owner;
    if (!owned) continue;
    if (!released) {
      menu->setProperty(kMenuReleased, true);
      // Closed: its loop ends, its open submenu closes with it.
      menu->close();
      qInfo().noquote() << QStringLiteral("Context menu closed: %1").arg(why);
    }
    if (ownerGoes) {
      const auto actions = menu->findChildren<QAction*>();
      for (QAction* action : actions) action->setEnabled(false);
      // No longer a child of the owner, whose children go with it: the
      // presenter still owns it.
      menu->setParent(nullptr, menu->windowFlags());
    }
  }
}

void deleteAfterMenus(QWidget* window) {
  if (window == nullptr) return;
  if (!heldByMenu(window)) {
    window->deleteLater();
    return;
  }
  WidgetChain& waiting = waitingWindows();
  if (waiting.contains(QPointer<QWidget>(window))) return;
  waiting.append(window);
  qDebug().noquote() << QStringLiteral("Closed window kept until its menu has returned: %1")
                            .arg(QString::fromLatin1(window->metaObject()->className()));
}

bool menuReleased(const QMenu* menu) {
  return menu != nullptr && menu->property(kMenuReleased).toBool();
}

QString dialogText(QWidget* parent, const QString& title, const QString& label,
                   const QString& initial, bool* accepted) {
  QInputDialog dialog(parent);
  dialog.setWindowTitle(title);
  dialog.setLabelText(label);
  dialog.setInputMode(QInputDialog::TextInput);
  dialog.setTextValue(initial);
  prepareModal(&dialog);
  const bool ok = execDialog(&dialog) == QDialog::Accepted;
  if (accepted) {
    *accepted = ok;
  }
  return ok ? dialog.textValue() : QString();
}

QString dialogItem(QWidget* parent, const QString& title, const QString& label,
                   const QStringList& items, int current, bool* accepted) {
  QInputDialog dialog(parent);
  dialog.setWindowTitle(title);
  dialog.setLabelText(label);
  dialog.setComboBoxItems(items);
  dialog.setComboBoxEditable(false);
  if (current >= 0 && current < items.size()) {
    dialog.setTextValue(items[current]);
  }
  prepareModal(&dialog);
  const bool ok = execDialog(&dialog) == QDialog::Accepted;
  if (accepted) {
    *accepted = ok;
  }
  return ok ? dialog.textValue() : QString();
}

namespace {
QStringList fileNamesDialog(QWidget* parent, const QString& title, const QString& directory,
                            const QString& filter, QString* selectedFilter, QFileDialog::AcceptMode mode,
                            QFileDialog::FileMode fileMode, bool confirmOverwrite = true) {
  QFileDialog dialog(parent, title, directory, filter);
  prepareFileDialog(&dialog);
  if (!confirmOverwrite) {
    dialog.setOption(QFileDialog::DontConfirmOverwrite);
  }
  dialog.setAcceptMode(mode);
  dialog.setFileMode(fileMode);
  if (selectedFilter && !selectedFilter->isEmpty()) {
    dialog.selectNameFilter(*selectedFilter);
  }
  if (execDialog(&dialog) != QDialog::Accepted) {
    return {};
  }
  if (selectedFilter) {
    *selectedFilter = dialog.selectedNameFilter();
  }
  QList<QUrl> files;
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    files = nativeFileDialogUrls(&dialog);
  } else
#endif
  {
    files = dialog.selectedUrls();
  }
  QStringList paths;
  for (const QUrl& file : std::as_const(files)) {
    paths << file.toLocalFile();
  }
  return paths;
}

QString firstOf(const QStringList& paths) { return paths.isEmpty() ? QString() : paths.first(); }
} // namespace

QString dialogOpenFileName(QWidget* parent, const QString& title, const QString& directory,
                           const QString& filter, QString* selectedFilter) {
  return firstOf(fileNamesDialog(parent, title, directory, filter, selectedFilter, QFileDialog::AcceptOpen,
                                 QFileDialog::ExistingFile));
}

QStringList dialogOpenFileNames(QWidget* parent, const QString& title, const QString& directory,
                                const QString& filter, QString* selectedFilter) {
  const QStringList paths = fileNamesDialog(parent, title, directory, filter, selectedFilter,
                                            QFileDialog::AcceptOpen, QFileDialog::ExistingFiles);
  if (paths.size() > 1) {
    qDebug().noquote() << QStringLiteral("File dialog %1: %2 files chosen").arg(title).arg(paths.size());
  }
  return paths;
}

QString dialogSaveFileName(QWidget* parent, const QString& title, const QString& directory,
                           const QString& filter, QString* selectedFilter) {
  return firstOf(fileNamesDialog(parent, title, directory, filter, selectedFilter, QFileDialog::AcceptSave,
                                 QFileDialog::AnyFile));
}

QString dialogSaveBaseName(QWidget* parent, const QString& title, const QString& directory, const QString& filter) {
  return firstOf(fileNamesDialog(parent, title, directory, filter, nullptr, QFileDialog::AcceptSave,
                                 QFileDialog::AnyFile, false));
}

QStringList dxfUnits(const QString& first) {
  QStringList units{first.isEmpty() ? QStringLiteral("mm") : first};
  for (const char* unit : {"mm", "cm", "m", "in", "ft"}) {
    const QString name = QLatin1String(unit);
    if (!units.contains(name)) {
      units << name;
    }
  }
  return units;
}

QString dxfUnitFilter(const QString& unit) {
  // The units a design can be in (core/expr's LengthUnit).
  const QString name = unit == QStringLiteral("mm")    ? QObject::tr("millimeters")
                       : unit == QStringLiteral("cm")  ? QObject::tr("centimeters")
                       : unit == QStringLiteral("m")   ? QObject::tr("meters")
                       : unit == QStringLiteral("in")  ? QObject::tr("inches")
                       : unit == QStringLiteral("ft")  ? QObject::tr("feet")
                       : unit == QStringLiteral("um")  ? QObject::tr("micrometers")
                       : unit == QStringLiteral("km")  ? QObject::tr("kilometers")
                       : unit == QStringLiteral("yd")  ? QObject::tr("yards")
                       : unit == QStringLiteral("mi")  ? QObject::tr("miles")
                       : unit == QStringLiteral("mil") ? QObject::tr("mils")
                                                       : unit;
  return QObject::tr("DXF drawing in %1 (*.dxf)").arg(name);
}

QString dialogSaveDxf(QWidget* parent, const QString& title, const QString& suggested, QString& unit) {
  const QStringList units = dxfUnits(unit);
  QStringList filters;
  for (const QString& each : units) {
    filters << dxfUnitFilter(each);
  }
  QString chosen = filters.first();
  const QString path = dialogSaveFileName(parent, title, suggested, filters.join(QStringLiteral(";;")), &chosen);
  if (path.isEmpty()) {
    return path;
  }
  const qsizetype at = filters.indexOf(chosen);
  unit = units.at(at < 0 ? 0 : at);
  qDebug().noquote() << QStringLiteral("%1 dialog: unit %2 (%3)").arg(title, unit, units.join(QStringLiteral(" | ")));
  return path;
}

namespace {
// The DXF versions a drawing's 2D drafting is written in by choice
// (mitcad#5131), newest first: $ACADVER, drafting_export_dxf's name, and
// the name in a file type.
struct DxfVersionRow {
  const char* code;
  const char* name;
  const char* label;
};
constexpr DxfVersionRow kDxfVersions[] = {
    {"AC1032", "r2018", "R2018"}, {"AC1027", "r2013", "R2013"}, {"AC1024", "r2010", "R2010"},
    {"AC1021", "r2007", "R2007"}, {"AC1018", "r2004", "R2004"}, {"AC1015", "r2000", "R2000"},
};
// The DXF writer's version for a drawing without one (NEW_VERSION).
constexpr char kNewDxfVersion[] = "AC1027";
} // namespace

QString dxfVersionLabel(const QString& code) {
  for (const DxfVersionRow& row : kDxfVersions) {
    if (code == QLatin1String(row.code)) {
      return QLatin1String(row.label);
    }
  }
  // Older versions a drawing may have been read in, written as they are.
  if (code == QLatin1String("AC1014")) {
    return QStringLiteral("R14");
  }
  if (code == QLatin1String("AC1012")) {
    return QStringLiteral("R13");
  }
  if (code == QLatin1String("AC1009")) {
    return QStringLiteral("R12");
  }
  return code;
}

QString dxfVersionName(const QString& code) {
  for (const DxfVersionRow& row : kDxfVersions) {
    if (code == QLatin1String(row.code)) {
      return QLatin1String(row.name);
    }
  }
  return {};
}

QString dialogSaveDxfVersion(QWidget* parent, const QString& title, const QString& suggested, QString& version) {
  QStringList codes{version.isEmpty() ? QString::fromLatin1(kNewDxfVersion) : version};
  for (const DxfVersionRow& row : kDxfVersions) {
    const QString code = QLatin1String(row.code);
    if (!codes.contains(code)) {
      codes << code;
    }
  }
  QStringList filters;
  QStringList labels;
  for (const QString& code : std::as_const(codes)) {
    labels << dxfVersionLabel(code);
    filters << QObject::tr("DXF %1 (*.dxf)").arg(labels.last());
  }
  QString chosen = filters.first();
  const QString path = dialogSaveFileName(parent, title, suggested, filters.join(QStringLiteral(";;")), &chosen);
  if (path.isEmpty()) {
    return path;
  }
  const qsizetype at = filters.indexOf(chosen);
  version = codes.at(at < 0 ? 0 : at);
  qDebug().noquote() << QStringLiteral("%1 dialog: version %2 (%3)")
                            .arg(title, dxfVersionLabel(version), labels.join(QStringLiteral(" | ")));
  return path;
}

QString dialogChooseFile(QWidget* parent, const QString& title, const QString& directory, const QString& filter,
                         const QString& acceptLabel, const QString& rejectLabel) {
  QFileDialog dialog(parent, title, directory, filter);
  prepareFileDialog(&dialog);
  dialog.setAcceptMode(QFileDialog::AcceptOpen);
  dialog.setFileMode(QFileDialog::ExistingFile);
  dialog.setLabelText(QFileDialog::Accept, acceptLabel);
  dialog.setLabelText(QFileDialog::Reject, rejectLabel);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return {};
  }
  QList<QUrl> files;
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    files = nativeFileDialogUrls(&dialog);
  } else
#endif
  {
    files = dialog.selectedUrls();
  }
  return files.isEmpty() ? QString() : files.first().toLocalFile();
}

QString dialogDirectory(QWidget* parent, const QString& title, const QString& directory) {
  QFileDialog dialog(parent, title, directory);
  prepareFileDialog(&dialog);
  dialog.setFileMode(QFileDialog::Directory);
  dialog.setOption(QFileDialog::ShowDirsOnly);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return {};
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    const auto urls = nativeFileDialogUrls(&dialog);
    return urls.isEmpty() ? QString() : urls.first().toLocalFile();
  }
#endif
  return dialog.selectedFiles().value(0);
}

QColor dialogColor(const QColor& initial, QWidget* parent, const QString& title,
                   QColorDialog::ColorDialogOptions options) {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (nativeDialogsActive()) {
    return getNativeColor(initial, parent, title, options);
  }
#endif
  return QColorDialog::getColor(initial, parent, title, options);
}

void prepareModal(QDialog* dialog) {
#ifdef MITCAD_MAC_UI
  const QWidget* parent = dialog != nullptr && dialog->parentWidget() != nullptr ? dialog->parentWidget()->window()
                                                                                 : nullptr;
  if (parent != nullptr && parent->isVisible() && qobject_cast<const QDialog*>(parent) == nullptr) {
    dialog->setWindowModality(Qt::WindowModal);
  }
#else
  Q_UNUSED(dialog);
#endif
}

namespace {

QMessageBox::StandardButton show(QMessageBox::Icon icon, QWidget* parent, const QString& title, const QString& text,
                                 QMessageBox::StandardButtons buttons, QMessageBox::StandardButton defaultButton) {
  // A warning, an error or a note may be (or end in) the model's message:
  // shown in the interface language (mitcad#1284). A question is MitCad's.
  QMessageBox box(icon, title, icon == QMessageBox::Question ? text : modelMessage(text), buttons, parent);
  // For the UI tests: its severity is the box's `icon` (mitcad#7862).
  box.setObjectName(QStringLiteral("messageBox"));
  box.setProperty(kMessageBoxTitleProperty, title);
  if (defaultButton != QMessageBox::NoButton) {
    box.setDefaultButton(defaultButton);
  }
  prepareModal(&box);
  execDialog(&box);
  return box.standardButton(box.clickedButton());
}

} // namespace

QMessageBox::StandardButton sheetWarning(QWidget* parent, const QString& title, const QString& text,
                                         QMessageBox::StandardButtons buttons,
                                         QMessageBox::StandardButton defaultButton) {
  return show(QMessageBox::Warning, parent, title, text, buttons, defaultButton);
}

QMessageBox::StandardButton sheetInformation(QWidget* parent, const QString& title, const QString& text,
                                             QMessageBox::StandardButtons buttons,
                                             QMessageBox::StandardButton defaultButton) {
  return show(QMessageBox::Information, parent, title, text, buttons, defaultButton);
}

QMessageBox::StandardButton sheetCritical(QWidget* parent, const QString& title, const QString& text,
                                          QMessageBox::StandardButtons buttons,
                                          QMessageBox::StandardButton defaultButton) {
  return show(QMessageBox::Critical, parent, title, text, buttons, defaultButton);
}

QMessageBox::StandardButton sheetQuestion(QWidget* parent, const QString& title, const QString& text,
                                          QMessageBox::StandardButtons buttons,
                                          QMessageBox::StandardButton defaultButton) {
  return show(QMessageBox::Question, parent, title, text, buttons, defaultButton);
}

} // namespace mitcad
