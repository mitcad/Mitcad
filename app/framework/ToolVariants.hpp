// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// The chosen variants of the tool families (mitcad#3202, GitHub
// mitcad/Mitcad#750). A family is a submenu of a toolbar group whose first
// command marked as a button is the default of a split button: the Sketch
// tab's Lines, Rectangles, Circles and Arcs. Its path is the submenu's,
// "SKETCH/CREATE/Lines".
//
// The Sketch Palette's family buttons show the variant chosen from their
// menus (`chosen`), the layout's default until one is chosen. Two options
// below the palette's groups, each independent of the other:
// - Remember variants (`remember`): the choices are kept in the settings
//   ("toolVariants/chosen", a map of family path to command id) and read
//   again by the next session, whatever design it opens or creates. Off:
//   nothing is kept, a new session starts from the layout's defaults, and
//   turning it off forgets what was kept.
// - Share with toolbar (`sync`): the toolbar's split buttons show the same
//   choices (`toolbarVariant`), and a variant chosen from a toolbar submenu
//   is chosen for both. Off: the toolbar keeps the layout's configured
//   default, whatever the palette chooses.
// Plain Qt Core: the unit test tool_variants reads it with settings of its
// own.
class ToolVariants : public QObject {
  Q_OBJECT

public:
  // The options and the remembered choices, read from the settings.
  explicit ToolVariants(QObject* parent = nullptr);

  // The application's one store, made on first use.
  static ToolVariants& instance();

  // The settings' keys: the two options and the remembered choices.
  static QString rememberKey();
  static QString syncKey();
  static QString chosenKey();

  // The variant chosen for the family from the palette (or, while shared,
  // the toolbar); "" when none is chosen (the layout's default).
  QString chosen(const QString& family) const;
  // The variant the toolbar's split button shows: the chosen one while
  // shared, else "" (the layout's configured default).
  QString toolbarVariant(const QString& family) const;
  // A variant chosen from the palette's family menu. Remembered while
  // `remember` is on; emits chosenChanged when it changes.
  void choose(const QString& family, const QString& id);
  // A variant chosen from the toolbar's submenu: chosen for both while
  // shared; ignored otherwise (the toolbar keeps its configured default).
  // Returns whether it was taken.
  bool chooseFromToolbar(const QString& family, const QString& id);
  // Every family's choice, for the log and the unit test.
  const QHash<QString, QString>& choices() const { return m_chosen; }

  bool remember() const { return m_remember; }
  // On: the current choices are kept at once; off: the kept ones are
  // forgotten (this session keeps its choices).
  void setRemember(bool on);
  bool sync() const { return m_sync; }
  // Emits toolbarChanged: the toolbar shows the choices, or its defaults.
  void setSync(bool on);

  // "Lines=sketch.line_midpoint, Rectangles=…" (the family's last part),
  // sorted, or "none", for the log.
  QString describe() const;

signals:
  // A family's chosen variant changed (in the palette, and in the toolbar
  // while shared).
  void chosenChanged(const QString& family);
  // What the toolbar shows changed for every family (Share with toolbar
  // turned on or off).
  void toolbarChanged();
  // Remember variants or Share with toolbar changed.
  void optionsChanged();

private:
  void save() const;

  QHash<QString, QString> m_chosen; // family path -> command id
  bool m_remember = false;
  bool m_sync = false;
};

} // namespace mitcad
