#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Checks that every source file of Mitcad's own code carries an SPDX licence
# identifier in its first lines (licence policy in docs/development.md).
# Formats without comments (JSON) and documents are exempt.
# Third-party code under third_party/ keeps its own headers.
# Also checks that PowerShell scripts (*.ps1) are pure ASCII and that shell
# scripts with a #! line are executable in git.
set -euo pipefail
cd "$(dirname "$0")/.."

list_files() {
  if git rev-parse --git-dir >/dev/null 2>&1; then
    git ls-files
  else
    find . \( -path ./build -o -name target \) -prune -o -type f -print | sed 's|^\./||'
  fi
}

# The files to check: Mitcad's own sources by their extension.
checked_files() {
  list_files | awk '
    /^third_party\// { next }
    /\.(rs|cpp|hpp|h|c|sh|py|ps1|cmd|cmake|nsh|toml|conf|svg)$/ || /(^|\/)CMakeLists\.txt$/ { print }'
}

# Some 19000 files are opened, one line or a few read of each. On a check
# node the tree is on a network file system and every open waits for the
# server: about 1 s of processor time took 10 to 70 s, one file after
# another (mitcad#7277). So a dozen readers share the list, each awk process
# reading a few hundred files (a process per file was slower still,
# mitcad#4838).
readers=12

# in_parallel <files each> <command...>: the command on the listed files
# (a line each on standard input), a dozen at a time. Fails when one fails.
in_parallel() {
  local each=$1
  shift
  tr '\n' '\0' | xargs -0 -P "$readers" -n "$each" "$@"
}

missing=0
checked_files | in_parallel 400 awk '
  BEGIN {
    for (a = 1; a < ARGC; a++) {
      file = ARGV[a]
      found = 0
      for (i = 0; i < 5 && (getline line < file) > 0; i++) {
        if (index(line, "SPDX-License-Identifier:")) { found = 1; break }
      }
      close(file)
      if (!found) { print "missing SPDX-License-Identifier: " file; bad = 1 }
    }
    exit bad
  }' | sort || missing=1

# PowerShell scripts stay pure ASCII: Windows PowerShell 5.1 reads a file
# without a byte order mark as ANSI, so a UTF-8 character in an expected
# text never matches (mitcad#1071; tools/ui-windows-lib.ps1's $Times).
# They are read whole, by the same readers.
non_ascii=$(checked_files | awk '/\.ps1$/' |
  LC_ALL=C in_parallel 50 grep -l $'[\x80-\xff]' -- | sort || true)
while IFS= read -r file; do
  [ -n "$file" ] || continue
  echo "non-ASCII bytes in a PowerShell script: $file"
  missing=1
done <<< "$non_ascii"

# A shell script with a #! line is executable in git: the exported source
# tree keeps git's modes, and a release build runs some scripts directly
# (tools/dev-env/fetch-cef.sh among them). Scripts without one are only
# sourced (versions.sh, the UI tests' libraries) and stay as they are.
if git rev-parse --git-dir >/dev/null 2>&1; then
  while read -r mode _ _ file; do
    case "$file" in third_party/*) continue ;; esac
    if [ "$mode" = 100644 ] && [ "$(head -c 2 "$file")" = '#!' ]; then
      echo "a script with #! not executable in git (git update-index --chmod=+x): $file"
      missing=1
    fi
  done < <(git ls-files -s -- '*.sh')
fi

exit "$missing"
