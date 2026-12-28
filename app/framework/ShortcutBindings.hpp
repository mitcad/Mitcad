// SPDX-License-Identifier: MIT
#pragma once

#include <QKeySequence>
#include <QList>
#include <QMap>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>

namespace mitcad {

// Potentially simultaneous states, independent of the current selection.
// A model feature which accepts profiles also has SketchShortcutContext.
// The 3D sketch drawing tools' context (mitcad#1661) is an overlay: while a
// drawing tool of a 3D sketch is active, the keys of its commands win over
// the same keys of the other contexts' commands (CommandRegistry::
// setShortcutOverlay: Up is Turn View Up's in the view and a sketch, and
// Placement Along Normal's while a 3D drawing tool is active). Its commands
// share no context with the others, so Keyboard Shortcuts reports no
// conflict between them. Not part of AllShortcutContexts, whose commands
// work everywhere else; EveryShortcutContext has it too.
// An open drawing is a context of its own (mitcad#6800): a drawing's command
// and one that would leave the drawing (CommandDef::inDrawing) may share a
// key, as a sketch's and a model command may.
enum ShortcutContext : unsigned {
  ModelShortcutContext = 1,
  SketchShortcutContext = 2,
  CommandShortcutContext = 4,
  Sketch3dToolShortcutContext = 8,
  DrawingShortcutContext = 16,
  AllShortcutContexts =
      ModelShortcutContext | SketchShortcutContext | CommandShortcutContext | DrawingShortcutContext,
  EveryShortcutContext = AllShortcutContexts | Sketch3dToolShortcutContext,
};

// A command's key in each context it lives in (mitcad#720), by context.
using ContextShortcuts = QMap<unsigned, QKeySequence>;

// A key's portable text from a settings value written by hand without its
// quotes, which an INI file reads as a list split at every comma: "G, L"
// as G and L, and "Ctrl+," as "Ctrl+" and an empty part (mitcad#2096: it
// came back as "Ctrl+, "). The commas are put back, and a comma right after
// a "+" or at a combination's start is the comma key, not the sequence's
// separator: "Ctrl+,", "Ctrl+,, G", ",".
inline QString shortcutTextFromList(const QStringList& parts) {
  const QString raw = parts.join(QLatin1Char(','));
  QStringList combinations;
  QString current;
  for (const QChar c : raw) {
    if (c == QLatin1Char(',') && !current.isEmpty() && !current.endsWith(QLatin1Char('+'))) {
      combinations.append(current);
      current.clear();
    } else if (!c.isSpace() || !current.isEmpty()) {
      current.append(c);
    }
  }
  if (!current.isEmpty()) combinations.append(current.trimmed());
  return combinations.join(QStringLiteral(", "));
}

// The single contexts of `contexts`, in the order the Keyboard Shortcuts
// window lists them: Model, Sketch, Command Panel, 3D Sketch Tool, Drawing.
inline QList<unsigned> shortcutContextList(unsigned contexts) {
  QList<unsigned> list;
  for (const unsigned context : {unsigned(ModelShortcutContext), unsigned(SketchShortcutContext),
                                 unsigned(CommandShortcutContext), unsigned(Sketch3dToolShortcutContext),
                                 unsigned(DrawingShortcutContext)}) {
    if ((contexts & context) != 0) list.append(context);
  }
  return list;
}

// "Model", "Sketch", "Command Panel" (while a command's panel is open), "3D
// Sketch Tool" (while a 3D sketch's drawing tool is active), "Drawing" (while
// a drawing is open); several joined by commas.
inline QString shortcutContextName(unsigned contexts) {
  QStringList names;
  for (const unsigned context : shortcutContextList(contexts)) {
    names.append(context == ModelShortcutContext     ? QObject::tr("3D View")
                 : context == SketchShortcutContext  ? QObject::tr("Sketch")
                 : context == CommandShortcutContext ? QObject::tr("Command Panel")
                 : context == DrawingShortcutContext ? QObject::tr("Drawing")
                                                     : QObject::tr("3D Sketch Tool"));
  }
  return names.join(QStringLiteral(", "));
}

// Where keys meet, for a sentence: "in the 3D view", "in a sketch", "while a
// command panel is open", "in a drawing", the last joined by "and".
inline QString shortcutContextPhrase(unsigned contexts) {
  QStringList parts;
  for (const unsigned context : shortcutContextList(contexts)) {
    parts.append(context == ModelShortcutContext     ? QObject::tr("in the 3D view")
                 : context == SketchShortcutContext  ? QObject::tr("in a sketch")
                 : context == CommandShortcutContext ? QObject::tr("while a command panel is open")
                 : context == DrawingShortcutContext ? QObject::tr("in a drawing")
                                                     : QObject::tr("while a 3D sketch's drawing tool is active"));
  }
  if (parts.size() < 2) return parts.value(0);
  const QString last = parts.takeLast();
  return QObject::tr("%1 and %2").arg(parts.join(QStringLiteral(", ")), last);
}

struct ShortcutBinding {
  QString id;
  QString name;
  unsigned contexts = AllShortcutContexts;
  QKeySequence primary;
  QKeySequence defaultPrimary;
  QList<QKeySequence> alternates;
  bool fixed = false;

  QList<QKeySequence> effectiveKeys() const {
    QList<QKeySequence> keys;
    if (!primary.isEmpty()) {
      keys.append(primary);
      if (primary == defaultPrimary) {
        for (const QKeySequence& alternate : alternates) {
          if (!alternate.isEmpty() && !keys.contains(alternate)) keys.append(alternate);
        }
      }
    }
    return keys;
  }
};

struct ShortcutConflict {
  ShortcutBinding first;
  ShortcutBinding second;
  QKeySequence keys;      // first's key
  unsigned contexts = 0;  // where both are active
  QKeySequence otherKeys; // second's key: the same, or one that starts with
                          // keys or that keys starts with (mitcad#2095)

  // Whether one key is the start of the other (E and E, X, C): the shorter
  // one runs first, and the longer one is never reached.
  bool prefix() const { return !otherKeys.isEmpty() && otherKeys != keys; }

  // "S is used by both Command Search and Fit Point Spline in a sketch.
  // Change one of them."; a key that starts another: "E (Extrude) is the
  // start of E, X, C (Line) in the 3D view. Change one of them."
  QString description() const {
    const QString key = keys.toString(QKeySequence::NativeText);
    if (prefix()) {
      const bool firstShorter = keys.count() < otherKeys.count();
      const ShortcutBinding& shorter = firstShorter ? first : second;
      const ShortcutBinding& longer = firstShorter ? second : first;
      const QString start = (firstShorter ? keys : otherKeys).toString(QKeySequence::NativeText);
      const QString whole = (firstShorter ? otherKeys : keys).toString(QKeySequence::NativeText);
      if (shorter.fixed) {
        return QObject::tr("%1 starts with %2, which is reserved for %3. Choose another key for %4.")
            .arg(whole, start, shorter.name, longer.name);
      }
      return QObject::tr("%1 (%2) is the start of %3 (%4) %5. Change one of them.")
          .arg(start, shorter.name, whole, longer.name, shortcutContextPhrase(contexts));
    }
    if (first.fixed || second.fixed) {
      const ShortcutBinding& reserved = first.fixed ? first : second;
      const ShortcutBinding& other = first.fixed ? second : first;
      return QObject::tr("%1 is reserved for %2. Choose another key for %3.").arg(key, reserved.name, other.name);
    }
    return QObject::tr("%1 is used by both %2 and %3 %4. Change one of them.")
        .arg(key, first.name, second.name, shortcutContextPhrase(contexts));
  }
};

// A configurable key and a configurable one that starts with it and is one
// key longer do not clash: a one-key and a two-key one (mitcad#6711: D and
// D, F), a two-key and a three-key one (mitcad#2900: G, R and G, R, R).
// After the shorter one the window waits a moment for the next key
// (ShortcutSequenceWait), and runs the shorter one's command when none
// comes. One key that starts three (E and E, X, C) and a reserved key still
// clash.
inline bool shortcutWaitsForLonger(const ShortcutBinding& first, const QKeySequence& a,
                                   const ShortcutBinding& second, const QKeySequence& b) {
  if (first.fixed || second.fixed) return false;
  const QKeySequence& shorter = a.count() < b.count() ? a : b;
  const QKeySequence& longer = a.count() < b.count() ? b : a;
  const bool oneLonger = (shorter.count() == 1 && longer.count() == 2) || (shorter.count() == 2 && longer.count() == 3);
  return oneLonger && shorter.matches(longer) == QKeySequence::PartialMatch;
}

// Two keys clash where both are active when they are the same or one is the
// start of the other (mitcad#2095: E and E, X, C): Qt runs the shorter one
// and never waits for the rest. A key and one that is one key longer are the
// exception (shortcutWaitsForLonger).
inline QList<ShortcutConflict> shortcutConflicts(const QList<ShortcutBinding>& bindings) {
  QList<ShortcutConflict> conflicts;
  for (qsizetype i = 0; i < bindings.size(); ++i) {
    for (qsizetype j = i + 1; j < bindings.size(); ++j) {
      const auto& first = bindings[i];
      const auto& second = bindings[j];
      if (first.id == second.id || !(first.contexts & second.contexts)) continue;
      for (const auto& a : first.effectiveKeys()) {
        for (const auto& b : second.effectiveKeys()) {
          if ((a.matches(b) != QKeySequence::NoMatch || b.matches(a) != QKeySequence::NoMatch) &&
              !shortcutWaitsForLonger(first, a, second, b)) {
            conflicts.append({first, second, a, first.contexts & second.contexts, b});
          }
        }
      }
    }
  }
  return conflicts;
}

// Do not erase legacy settings. Disable their runtime bindings until the
// user repairs them, preserving every menu action. Defaults and fixed keys
// win over custom bindings; two colliding custom bindings are both disabled.
inline QSet<QString> conflictingShortcutIds(const QList<ShortcutConflict>& conflicts) {
  QSet<QString> disabled;
  for (const auto& conflict : conflicts) {
    const bool customFirst = !conflict.first.fixed &&
                             conflict.first.primary != conflict.first.defaultPrimary;
    const bool customSecond = !conflict.second.fixed &&
                              conflict.second.primary != conflict.second.defaultPrimary;
    if (customFirst) disabled.insert(conflict.first.id);
    if (customSecond) disabled.insert(conflict.second.id);
    if (!customFirst && !customSecond) {
      if (!conflict.first.fixed) disabled.insert(conflict.first.id);
      if (!conflict.second.fixed) disabled.insert(conflict.second.id);
    }
  }
  return disabled;
}

// OK and Share with AI's keys in Add Comment's panel (mitcad#7113). Not
// Ctrl+Enter, which is OK in a panel's text box of several lines.
inline QList<QKeySequence> shareCommentKeys() {
  return {QKeySequence(Qt::ALT | Qt::Key_Return), QKeySequence(Qt::ALT | Qt::Key_Enter)};
}

// These keys are installed outside the configurable command registry.
// Their names are the ones users see in menus, context menus and command
// panels (conflict messages name them), not descriptions of where a key
// works.
inline QList<ShortcutBinding> fixedShortcutBindings() {
  QList<ShortcutBinding> bindings;
  const auto add = [&bindings](const char* id, const QString& name, const QKeySequence& key,
                               unsigned contexts = AllShortcutContexts) {
    if (!key.isEmpty()) bindings.append({QString::fromLatin1(id), name, contexts, key, key, {}, true});
  };
  // Open, Close, Save, Save As and Exit are registry commands with keys of
  // their own since mitcad#1090 (files/FileCommands.cpp), changed like any
  // other command's.
  // A text field's Cut, Copy and Paste, the last two also Copy and Paste of
  // the selected components and bodies (mitcad#6585: MainWindow::
  // clipboardKey), named as the menus name them. In a sketch they are the
  // sketch's own commands (sketch.cut, sketch.copy, sketch.paste;
  // mitcad#788), which a focused text field still takes first: QLineEdit
  // accepts the ShortcutOverride for them.
  constexpr unsigned outsideSketches = ModelShortcutContext | CommandShortcutContext | DrawingShortcutContext;
  add("edit.cut", QObject::tr("Cut Text"), QKeySequence::Cut, outsideSketches);
  add("edit.copy", QObject::tr("Copy"), QKeySequence::Copy, outsideSketches);
  add("edit.paste", QObject::tr("Paste"), QKeySequence::Paste, outsideSketches);
  add("edit.select_all", QObject::tr("Select All"), QKeySequence::SelectAll);
  // Search Timeline, Rename and Delete work while the Browser or the
  // timeline has the keyboard focus; Delete is also an open drawing's.
  constexpr unsigned modelOrDrawing = ModelShortcutContext | DrawingShortcutContext;
  add("view.search_timeline", QObject::tr("Search Timeline"), QKeySequence::Find);
  add("browser.rename", QObject::tr("Rename"), QKeySequence(Qt::Key_F2), modelOrDrawing);
  // Collection mutations require model idle, so they are exclusive with
  // sketch.delete. A global Model/Any command still conflicts with them.
  add("browser.delete", QObject::tr("Delete"), QKeySequence(Qt::Key_Delete), modelOrDrawing);
#ifdef Q_OS_MACOS
  add("browser.delete", QObject::tr("Delete"), QKeySequence(Qt::Key_Backspace), modelOrDrawing);
#endif
  // Enter and Esc are OK and Cancel of a command panel; Esc also clears
  // the selection.
  add("command.accept", QObject::tr("OK"), QKeySequence(Qt::Key_Return));
  add("command.accept", QObject::tr("OK"), QKeySequence(Qt::Key_Enter));
  add("command.cancel", QObject::tr("Cancel"), QKeySequence(Qt::Key_Escape));
  for (const QKeySequence& key : shareCommentKeys()) {
    add("command.accept_and_share", QObject::tr("OK and Share with AI"), key, CommandShortcutContext);
  }
// System keys of every macOS application (the application menu and the
// window), whatever the presentation: reserved so that no command takes them.
#ifdef Q_OS_MACOS
  add("window.minimize", QObject::tr("Minimize"), QKeySequence(Qt::CTRL | Qt::Key_M));
  add("application.hide", QObject::tr("Hide MitCad"), QKeySequence(Qt::CTRL | Qt::Key_H));
  add("application.hide_others", QObject::tr("Hide Others"), QKeySequence(Qt::CTRL | Qt::ALT | Qt::Key_H));
  // Qt Meta represents the physical Control key on macOS.
  add("window.full_screen", QObject::tr("Enter Full Screen"), QKeySequence(Qt::CTRL | Qt::META | Qt::Key_F));
#endif
  return bindings;
}

// A reserved key's read-only row in Keyboard Shortcuts (mitcad#730): one
// per name, with every key of it (OK: Return and Enter) and the contexts
// where they work.
struct ReservedShortcut {
  QString id;
  QString name;
  unsigned contexts = 0;
  QList<QKeySequence> keys;
  // Search Timeline, Rename and Delete: only while the Browser or the
  // timeline has the keyboard focus (BrowserPanel, TimelineWidget).
  bool browserFocus = false;
};

// The reserved keys by name, in the order of fixedShortcutBindings().
inline QList<ReservedShortcut> reservedShortcuts() {
  QList<ReservedShortcut> rows;
  for (const ShortcutBinding& binding : fixedShortcutBindings()) {
    ReservedShortcut* row = nullptr;
    for (ReservedShortcut& entry : rows) {
      if (entry.id == binding.id) row = &entry;
    }
    if (row == nullptr) {
      const bool browserFocus = binding.id == QLatin1String("view.search_timeline") ||
                                binding.id == QLatin1String("browser.rename") ||
                                binding.id == QLatin1String("browser.delete");
      rows.append({binding.id, binding.name, 0, {}, browserFocus});
      row = &rows.last();
    }
    row->contexts |= binding.contexts;
    if (!row->keys.contains(binding.primary)) row->keys.append(binding.primary);
  }
  return rows;
}

// Disabled shortcuts pressed (mitcad#3804, GitHub mitcad/Mitcad#1282).
//
// The conflicts that keep `typed` from a command whose key it is, where
// that command's key would work now: a side of the conflict that
// conflictingShortcutIds disabled (`disabled`), whose key is `typed` and
// whose contexts meet `active` (the window's context, with an overlay).
// A disabled command has no key in any of its contexts, so its key
// pressed in the 3D view says why even when the two keys meet only in a
// sketch. `longer` (may be null): such a disabled key starts with `typed`
// (G of G, L), so the next key may still complete it.
inline QList<ShortcutConflict> disabledShortcutConflicts(const QList<ShortcutConflict>& conflicts,
                                                         const QSet<QString>& disabled, const QKeySequence& typed,
                                                         unsigned active, bool* longer) {
  QList<ShortcutConflict> found;
  if (longer != nullptr) *longer = false;
  if (typed.isEmpty()) return found;
  for (const ShortcutConflict& conflict : conflicts) {
    bool hit = false;
    for (const bool firstSide : {true, false}) {
      const ShortcutBinding& binding = firstSide ? conflict.first : conflict.second;
      const QKeySequence& key = firstSide ? conflict.keys : conflict.otherKeys;
      if (binding.fixed || !disabled.contains(binding.id) || (binding.contexts & active) == 0) continue;
      if (key == typed) {
        hit = true;
      } else if (longer != nullptr && typed.matches(key) == QKeySequence::PartialMatch) {
        *longer = true;
      }
    }
    if (hit) found.append(conflict);
  }
  return found;
}

// The context Keyboard Shortcuts shows such conflicts in: the one where
// their keys meet; where they meet in several, `current` when it is one
// of them, else every context (EveryShortcutContext).
inline unsigned shortcutConflictContext(const QList<ShortcutConflict>& conflicts, unsigned current) {
  unsigned meet = 0;
  for (const ShortcutConflict& conflict : conflicts) meet |= conflict.contexts;
  if (shortcutContextList(meet).size() == 1) return meet;
  if ((meet & current) != 0 && shortcutContextList(current).size() == 1) return current;
  return EveryShortcutContext;
}

// The message band's words for a disabled shortcut pressed: "The shortcut
// A is disabled because it conflicts: A is used by both Hide/Show
// Constraints and Dimensions and Origins in a sketch. Change one of
// them." (each conflict's words once).
inline QString disabledShortcutMessage(const QKeySequence& typed, const QList<ShortcutConflict>& conflicts) {
  QStringList words;
  for (const ShortcutConflict& conflict : conflicts) {
    const QString text = conflict.description();
    if (!words.contains(text)) words.append(text);
  }
  return QObject::tr("The shortcut %1 is disabled because it conflicts: %2")
      .arg(typed.toString(QKeySequence::NativeText), words.join(QLatin1Char(' ')));
}

} // namespace mitcad
