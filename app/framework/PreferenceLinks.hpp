// SPDX-License-Identifier: MIT
#pragma once

// A field's link to the preference behind it (mitcad#3246, GitHub
// mitcad/Mitcad#857; app/COMMANDS.md "A field's preference link"): a small
// settings button beside a command panel field or a Sketch Palette option
// whose value, or starting value, a saved preference gives. Its tooltip and
// accessible name name the preference (Preferences › General › Extrude
// starts with; Settings on macOS) and say when it applies; a click, Space
// or Return opens Preferences on the setting's page and sub-tab, the
// setting brought into view, painted as a search match and given the
// keyboard (ViewController::showPreferences). An input with no preference
// behind it has no button, and neither has an edit that keeps its own value.
//
// The table in PreferenceLinks.cpp is the one mapping from fields to
// settings. A link names its page by the page's id and its control by the
// control's object name, which are the same in every interface language;
// the shown name is the page's name and the setting's own label as
// Preferences shows them, translated as there.

#include <functional>
#include <vector>

#include <QCoreApplication>
#include <QString>
#include <QToolButton>

class QEvent;
class QKeyEvent;
class QObject;
class QWidget;

namespace mitcad {

// When a preference acts on the field.
enum class PreferenceApplies {
  // It gives the starting value; a change in the field acts on this
  // command or sketch only, and a changed setting on the next one.
  Start,
  // It also acts on what is open while it changes.
  Session,
};

struct PreferenceLink {
  const char* id;       // stable: "extrude_start"
  const char* page;     // the Preferences page's id: "general"
  const char* pageName; // the page's name, translated in the context View
  const char* control;  // the setting's control's object name
  const char* label;    // the setting's label, translated as Preferences translates it
  const char* labelContext;
  const char* when;     // when it applies, translated in PreferenceLinks' context
  PreferenceApplies applies;
};

// The links' ids (PreferenceLink::id).
inline constexpr char kShowProfilesLink[] = "show_profiles_on_open";
inline constexpr char kExtrudeStartLink[] = "extrude_start";
inline constexpr char kDefaultDistanceLink[] = "default_distance";
// Project's Project the Face's Edges into a Sketch on a Face (mitcad#4700).
inline constexpr char kProjectFaceLink[] = "project_face_on_create";

struct CommandDef;
struct InputDef;

// The preference behind an input of `def` in a command panel (a link's
// id): InputDef::preferenceLink, Default distance for a `defaultDistance`
// length (CommandSession::setDefaults), Extrude starts with for the
// Operation of a command with `autoOperation`
// (CommandSession::startAutoOperation). Empty for an edit, which keeps its
// own values, and for an input with none: such a row has no settings
// button.
QString preferenceLinkOf(const CommandDef& def, const InputDef& input, bool editing);

class PreferenceLinks {
  Q_DECLARE_TR_FUNCTIONS(mitcad::PreferenceLinks)

public:
  // Every link, in the order of Preferences' pages.
  static const std::vector<PreferenceLink>& all();
  // The link of `id`; nullptr for none.
  static const PreferenceLink* find(const QString& id);

  // "Preferences › General › Extrude starts with" (Settings on macOS): the
  // page's name and the setting's label as Preferences shows them, without
  // mnemonic and colon.
  static QString settingPath(const PreferenceLink& link);
  // The setting's label alone, as settingPath shows it.
  static QString settingName(const PreferenceLink& link);
  // The button's accessible name: what it opens and whether the setting
  // gives a starting value or acts on what is open too ("Starting value
  // from Preferences › General › Extrude starts with").
  static QString accessibleName(const PreferenceLink& link);
  // The button's tooltip: the accessible name and when it applies.
  static QString tooltip(const PreferenceLink& link);
  // The button's accessible description: when it applies and what a click
  // does.
  static QString accessibleDescription(const PreferenceLink& link);

  // What opens Preferences on a page (its id) at a control (its object
  // name) for the widgets under `host` (a design window, with the cards and
  // panels it owns): set by the window's ViewController, kept while `owner`
  // lives.
  using Opener = std::function<void(const QString& page, const QString& control)>;
  static void setOpener(QWidget* host, QObject* owner, Opener opener);
  // Opens the setting of `id` for a button under `from` (its window's
  // opener: the first host above it, else the active window's, else any),
  // once the event that asked has returned. False for an unknown id or
  // with no opener.
  static bool open(const QString& id, QWidget* from);
};

// The button (mitcad#3246): the `settings` icon at a row's icon size (16),
// flat, after the field it is about. It takes the keyboard by Tab (the
// command panel adds it to its own Tab order after its field) and opens
// the setting on a click, Space, Return or Enter. Logged as "Preference
// link <id> opened" when used. Named "preference_<name>" by its owner.
class PreferenceLinkButton : public QToolButton {
  Q_OBJECT

public:
  explicit PreferenceLinkButton(const PreferenceLink& link, QWidget* parent = nullptr);
  // A button for the link of `id`; nullptr for an unknown id.
  static PreferenceLinkButton* create(const QString& id, QWidget* parent = nullptr);

  QString linkId() const { return m_id; }

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  void applyTexts();

  QString m_id;
};

} // namespace mitcad
