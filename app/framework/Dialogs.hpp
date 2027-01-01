// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <QMessageBox>
#include <QColorDialog>
#include <QString>
#include <QStringList>

class QDialog;
class QFileDialog;
class QMenu;
class QAction;
class QPoint;
class QProgressDialog;
class QWidget;

namespace mitcad {

// On macOS a dialog that is modal to a window of the application is a sheet
// that hangs from the window's title bar, and Qt makes one of a dialog that
// is window modal. This makes the dialog window modal before exec() or
// open(); elsewhere, and for a dialog with no parent window or whose parent
// is a dialog itself (sheets do not nest) or not shown yet, it does nothing and the dialog
// stays application modal.
void prepareModal(QDialog* dialog);

// Shared dialog/menu dispatch. The native frontend uses AppKit controls;
// the other frontends retain their existing Qt presentations.
int execDialog(QDialog* dialog);
// The supplied title, including on platforms that hide message-box titles.
inline constexpr char kMessageBoxTitleProperty[] = "mitcadMessageBoxTitle";
// Whether execDialog shows the system's own file dialog for it, not Qt's
// (Windows: Explorer's, with its shell extensions, on the UI thread). While
// it runs, a hang's line has kSystemFileDialogStep (mitcad#6553,
// HangWatchdog::UiStep). Elsewhere false: their hang lines name no step.
bool systemFileDialog(const QDialog* dialog);
inline constexpr char kSystemFileDialogStep[] = "the system's file dialog";
// Call before selecting a file or name filter. AppKit panels read the
// hidden widget presenter's initial values before QFileDialog is shown.
void prepareFileDialog(QFileDialog* dialog);
void showDialog(QWidget* widget);
// QDialog::open through the shared dispatch (mitcad#1353): window modal
// and shown without a loop of its own, its result through finished,
// accepted or rejected. The native frontend presents it as an AppKit sheet
// on its window; the others call open(), a sheet on macOS too.
void openDialog(QDialog* dialog);
void waitDialogUntil(const std::function<bool()>& completed);
// Call before setValue or the minimum-duration timer can show a progress
// dialog. Native mode keeps the Qt presenter hidden and forwards its show
// lifecycle to an AppKit progress sheet.
void prepareProgressDialog(QProgressDialog* dialog);
// The menu shown at a global position until it is chosen from or closed,
// with the native frontend's presenter or Qt's; the action chosen, if any.
// nullptr also when releaseMenusOf closed it meanwhile.
QAction* execMenu(QMenu* menu, const QPoint& position);
// The menus execMenu shows now whose parent is `owner` or inside it closed,
// as their design closes (mitcad#3341): execMenu returns nullptr for them.
// With `ownerGoes` (the owner's window is destroyed next) the owner also
// gives them up: its teardown, also one in a menu's own event loop, then
// never frees a menu that its presenter (often a stack object) still owns,
// and the menus' own actions are disabled, since the native presenter
// triggers its choice itself. Logs "Context menu closed: <why>" for each.
void releaseMenusOf(QWidget* owner, const QString& why, bool ownerGoes);
// Deletes a closed window (deleteLater), but not while an execMenu runs for
// a menu of it (mitcad#6568): asked for in that menu's own event loop, Qt
// would delete the window there, under the functions that show the menu
// and those that wait below them, whose stack objects (a menu, a dialog)
// may be the window's children, freed twice then. The window goes once
// each such execMenu has returned. For a document window and its frame.
void deleteAfterMenus(QWidget* window);
// Whether releaseMenusOf released this menu while execMenu showed it: the
// caller's code after execMenu leaves the menu's owner alone, which may be
// gone.
bool menuReleased(const QMenu* menu);
QString dialogText(QWidget* parent, const QString& title, const QString& label,
                   const QString& initial, bool* accepted);
QString dialogItem(QWidget* parent, const QString& title, const QString& label,
                   const QStringList& items, int current, bool* accepted);
QString dialogOpenFileName(QWidget* parent, const QString& title = {}, const QString& directory = {},
                           const QString& filter = {}, QString* selectedFilter = nullptr);
// The same choosing one file or more (File › Import, mitcad#1894); logs
// "File dialog <title>: <n> files chosen" for more than one.
QStringList dialogOpenFileNames(QWidget* parent, const QString& title = {}, const QString& directory = {},
                                const QString& filter = {}, QString* selectedFilter = nullptr);
QString dialogSaveFileName(QWidget* parent, const QString& title = {}, const QString& directory = {},
                           const QString& filter = {}, QString* selectedFilter = nullptr);
// The same for a name that several files are named after (Split output by
// tool, mitcad#8006): it asks nothing about a file of that name, which is
// not written. The caller asks about those that are.
QString dialogSaveBaseName(QWidget* parent, const QString& title, const QString& directory, const QString& filter);
QString dialogDirectory(QWidget* parent, const QString& title = {}, const QString& directory = {});
// The save dialog of a DXF export (mitcad#1408): its file types are the
// length units the file can be written in ("DXF drawing in inches
// (*.dxf)"), `unit` (mm, in, …: the design's) first and chosen; on
// return `unit` is the one chosen. Empty when cancelled.
QString dialogSaveDxf(QWidget* parent, const QString& title, const QString& suggested, QString& unit);
// The units a DXF export offers: `first` (the design's), then mm, cm, m,
// in and ft.
QStringList dxfUnits(const QString& first);
// "DXF drawing in inches (*.dxf)": the save dialog's file type of a unit.
QString dxfUnitFilter(const QString& unit);
// The save dialog of a drawing's 2D drafting as DXF (mitcad#5131): its file
// types are the DXF versions it can be written in ("DXF R2018 (*.dxf)"),
// `version` (the drawing's own $ACADVER, AC1027 when empty) first and
// chosen, then R2018 to R2000; on return `version` is the $ACADVER chosen.
// Empty when cancelled.
QString dialogSaveDxfVersion(QWidget* parent, const QString& title, const QString& suggested, QString& version);
// A DXF version's name in a file type ("R2018") from its $ACADVER
// ("AC1032"); the code itself for one not known.
QString dxfVersionLabel(const QString& code);
// The name drafting_export_dxf takes for a version ("r2018") from its
// $ACADVER; empty for one it does not write.
QString dxfVersionName(const QString& code);
// An existing file, with the dialog's buttons named (Use, Skip): a file the
// user may decline to give (mitcad#196). Empty when declined.
QString dialogChooseFile(QWidget* parent, const QString& title, const QString& directory, const QString& filter,
                         const QString& acceptLabel, const QString& rejectLabel);
QColor dialogColor(const QColor& initial, QWidget* parent, const QString& title = {},
                   QColorDialog::ColorDialogOptions options = {});

// QMessageBox::warning, information and question as sheets (prepareModal),
// with the same arguments and result.
QMessageBox::StandardButton sheetWarning(QWidget* parent, const QString& title, const QString& text,
                                         QMessageBox::StandardButtons buttons = QMessageBox::Ok,
                                         QMessageBox::StandardButton defaultButton = QMessageBox::NoButton);
QMessageBox::StandardButton sheetInformation(QWidget* parent, const QString& title, const QString& text,
                                             QMessageBox::StandardButtons buttons = QMessageBox::Ok,
                                             QMessageBox::StandardButton defaultButton = QMessageBox::NoButton);
// An error's dialog (mitcad#1040, docs/ui-conventions.md "Messages and
// severity"): what was asked did not happen (a file not read or not
// written, an internal error); the Critical icon.
QMessageBox::StandardButton sheetCritical(QWidget* parent, const QString& title, const QString& text,
                                          QMessageBox::StandardButtons buttons = QMessageBox::Ok,
                                          QMessageBox::StandardButton defaultButton = QMessageBox::NoButton);
QMessageBox::StandardButton sheetQuestion(QWidget* parent, const QString& title, const QString& text,
                                          QMessageBox::StandardButtons buttons = QMessageBox::StandardButtons(
                                              QMessageBox::Yes | QMessageBox::No),
                                          QMessageBox::StandardButton defaultButton = QMessageBox::NoButton);

} // namespace mitcad
