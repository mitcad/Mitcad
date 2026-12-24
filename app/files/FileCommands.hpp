// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <vector>

#include "../framework/Command.hpp"

namespace mitcad {

// What Revert (mitcad#6256) asks of the window's design.
struct RevertState {
  bool inPlace = false;  // Edit in Place shows a linked design here
  bool readOnly = false; // the window writes nothing to the file
  bool hasFile = false;  // it was saved once
  bool modified = false; // a change since it was saved

  bool available() const { return !inPlace && !readOnly && hasFile && modified; }
};

// What the File menu's document commands do (MainWindow: openDocument,
// closeDocument, save, saveAs, revertDocument, close).
struct FileCommandRuns {
  std::function<void()> open;
  std::function<void()> close;
  std::function<void()> save;
  std::function<void()> saveAs;
  std::function<void()> exit;
  // Whether Save has something to do: a change since the design was saved,
  // an untitled design or a read-only window (which saves a copy).
  std::function<bool()> saveEnabled;
  // Drops the unsaved changes, after a warning, and whether there are any.
  std::function<void()> revert;
  std::function<RevertState()> revertState;
};

// The File menu's document commands as registry commands (mitcad#1090, until
// then plain menu actions): Open (file.open), Close (file.close), Save
// (file.save), Save As (file.save_as), Revert (file.revert, no key;
// mitcad#6256) and Exit (file.exit), with their keys (Ctrl+O, Ctrl+W,
// Ctrl+S, Ctrl+Shift+S, the platform's Quit), tooltips and
// search keywords; in the File menu (no tab), in every mode and while a
// command's panel is open, as the menu's actions were.
std::vector<CommandDef> fileDocumentCommands(const FileCommandRuns& runs);

} // namespace mitcad
