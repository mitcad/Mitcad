# SPDX-License-Identifier: MIT
# Profile Frame's default row and one-step swap in the shared Qt test.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-build-line-frame'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiSettings 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$scripts = Join-Path $PSScriptRoot 'ui-scripts'

function Run-Cli([string]$What, [string[]]$Arguments) {
  $output = Ui-Run $Cli @Arguments
  if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli ${What}: $($output -join ' / ')" }
}

$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Ui-Fail 'git is not installed: the test library cannot be fetched' }
$env:GIT_CONFIG_GLOBAL = Join-Path $work 'gitconfig'
Set-Content -Encoding ascii $env:GIT_CONFIG_GLOBAL ''
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:MITCAD_LIBRARIES_DIR = Join-Path $work 'cache'
$library = Join-Path $work 'test-profiles'

function Run-LibraryGit([string[]]$Arguments) {
  $output = & git -C $library -c user.name=T -c user.email=t@example.invalid @Arguments 2>&1
  if ($LASTEXITCODE -ne 0) { Ui-Fail "test library git $($Arguments -join ' '): $($output -join ' / ')" }
}

Run-Cli 'library init' @('library', 'init', $library, '--id', 'test-profiles', '--name', 'Test profiles', '--license', 'MIT')
New-Item -ItemType Directory -Force (Join-Path $library 'profiles') | Out-Null
Run-Cli 'profile' @('run', (Join-Path $scripts 'derived-part-edit-profile.json'), '--save',
                    (Join-Path $library 'profiles\p-rows-test.mitcad'))
Copy-Item (Join-Path $scripts 'derived-part-edit-library.json') (Join-Path $library 'mitcad-library.json')
Run-LibraryGit @('add', '-A')
Run-LibraryGit @('commit', '-q', '-m', 'Test part')
Run-LibraryGit @('tag', 'v1.0.0')
Run-Cli 'library fetch' @('library', 'fetch', $library)

$designJson = Join-Path $work 'design.json'
$template = [System.IO.File]::ReadAllText((Join-Path $scripts 'build-line-frame.json'))
$libraryUrl = ConvertTo-Json -InputObject $library -Compress
[System.IO.File]::WriteAllText($designJson, $template.Replace('"LIBRARY_URL"', $libraryUrl))
$design = Join-Path $work 'build-line-frame.mitcad'
Run-Cli 'design' @('run', $designJson, '--save', $design)

# Fetch a newer default after placing the original default in the design.
$profileV2 = Join-Path $work 'profile-v2.json'
$profile = [System.IO.File]::ReadAllText((Join-Path $scripts 'derived-part-edit-profile.json'))
[System.IO.File]::WriteAllText($profileV2, $profile.Replace('"default": "Small"', '"default": "Large"'))
Run-Cli 'new default' @('run', $profileV2, '--save', (Join-Path $library 'profiles\p-rows-test.mitcad'), '--force')
$manifest = [System.IO.File]::ReadAllText((Join-Path $scripts 'derived-part-edit-library.json'))
[System.IO.File]::WriteAllText((Join-Path $library 'mitcad-library.json'),
                              $manifest.Replace('"library_version": "1.0.0"', '"library_version": "1.1.0"'))
Run-LibraryGit @('add', '-A')
Run-LibraryGit @('commit', '-q', '-m', 'Make Large the default')
Run-LibraryGit @('tag', 'v1.1.0')
Run-Cli 'fetch new default' @('library', 'fetch', $library)

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $scripts 'build-line-frame.mitcad-ui'
Ui-StartApp 'build-line-frame' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'profile frame driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "profile frame driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'the default row stayed and the frame swapped in one undo step'
if ((Ui-CountLog '(?m)^TestDriver: FAIL([\s]|$)') -gt 0) { Ui-Fail 'a shared driver assertion failed' }
Ui-StopApp
Write-Host 'PASS: Qt profile frame'
