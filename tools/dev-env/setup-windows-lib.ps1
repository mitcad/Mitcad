# SPDX-License-Identifier: MIT
# Shared by setup-windows.ps1 and setup-ccache-windows.ps1, which dot-source it.

# The absolute form of a folder's path, which need not exist, without a
# trailing separator (a drive's root keeps its own: D:\).
function Get-FullPath([string]$Path) {
  # A bare drive would mean the drive's current folder.
  if ($Path -match '^[A-Za-z]:$') { $Path += '\' }
  $full = [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path))
  $trimmed = $full.TrimEnd('\', '/')
  if ($trimmed -match '^[A-Za-z]:$') { return "$trimmed\" }
  return $trimmed
}

# Runs a move or a removal, again every half a second while Windows denies it,
# for 30 seconds at most; then its error stands. A folder with an open file in
# it can be neither moved nor removed, and a virus scanner holds each new
# program for a moment after it is unpacked (mitcad#7619).
function Invoke-WhenFree([scriptblock]$Action) {
  for ($triesLeft = 60; ; $triesLeft--) {
    try {
      & $Action
      return
    } catch [IO.IOException], [UnauthorizedAccessException] {
      if ($triesLeft -le 0) { throw }
      Start-Sleep -Milliseconds 500
    }
  }
}
