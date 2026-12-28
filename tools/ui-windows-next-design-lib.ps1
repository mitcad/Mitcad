# SPDX-License-Identifier: MIT
# Helpers for Windows UI tests that go on to their next design in the
# running application instead of starting it again. Dot-source this file
# after ui-windows-lib.ps1; it is not a script.
#
# A design opened (Ctrl+O) or made (Ctrl+N) gets a tab of its own in the
# same window, and the design before stays as it is, its changes unsaved
# and nothing asked (WindowManager::openFile and newDocument). So
# $script:UiWindow stays the right window, and the log goes on: it is one
# file for every design. A line an earlier design may have logged too is
# asked for with Ui-ExpectNew or Ui-ExpectDesign, and "no X in the log"
# looks through Ui-DesignLines. A command or a sketch the design before is
# in is ended first.

$script:UiDesignMark = 0
$script:UiDesignProcess = 0

# The design's lines begin here: the mark is set too.
function Ui-MarkDesign {
  Ui-Mark
  $script:UiDesignMark = $script:UiMark
  $script:UiDesignProcess = $script:UiProcess.Id
}

# Ui-OpenNext path [seconds]: the design opened with Ctrl+O and its path
# typed. The mark (Ui-Mark) stays where the open began.
function Ui-OpenNext([string]$Path, [int]$Seconds = 60) {
  Ui-WaitIdle
  Ui-MarkDesign
  Ui-Step "open $(Split-Path -Leaf $Path) (Ctrl+O)" { Ui-Key 'ctrl+o' }
  Ui-Step 'type its path' {
    Ui-FocusDialog '^Open$'
    Ui-TypePath $Path
    Ui-FocusMain
  }
  Ui-ExpectNew "Opened $($Path -replace '\\', '/')" 'opened in the running application' $Seconds
  Ui-WaitIdle
}

# Ui-NewNext: an empty design beside the one shown (Ctrl+N), which has
# changes or a file: an untouched empty one would be taken again.
function Ui-NewNext {
  Ui-WaitIdle
  Ui-MarkDesign
  Ui-Step 'new design (Ctrl+N)' { Ui-Key 'ctrl+n' }
  Ui-ExpectNew 'Document window created: ' 'the new design in a tab of its own' 20
  Ui-ExpectNew 'New document' 'a new design' 20
  Ui-WaitIdle
}

# Ui-DesignLines: the log's lines since the last Ui-OpenNext or Ui-NewNext,
# all of them where this start of the app had none.
function Ui-DesignLines {
  $lines = @(Ui-LogLines)
  $from = 0
  if ($script:UiProcess -and $script:UiProcess.Id -eq $script:UiDesignProcess) {
    $from = [Math]::Max(0, $script:UiDesignMark)
  }
  if ($from -ge $lines.Count) { return @() }
  return $lines[$from..($lines.Count - 1)]
}

# Ui-ExpectDesign "text" "description" [seconds]: Ui-ExpectLog for the lines
# of Ui-DesignLines.
function Ui-ExpectDesign([string]$Text, [string]$Description, [int]$Seconds = 6) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    foreach ($line in @(Ui-DesignLines)) {
      if ($line.Contains($Text)) { Write-Host "ok   $Description"; return }
    }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt $Seconds * 1000)
  Ui-Fail "${Description}: '$Text' not in the log since the design was opened"
}
