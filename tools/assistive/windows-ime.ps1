# Try the language capabilities supplied by this Windows image.
param([ValidateSet('ja-JP', 'zh-CN')][string]$Language)
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires a hosted runner' }
$record = "out/results/$Language.txt"
. "$PSScriptRoot/windows-language.ps1"
"Windows $([Environment]::OSVersion.Version)" | Set-Content $record -Encoding utf8
try {
    Install-BasicLanguage $Language $record
    Set-InputLanguage $Language $record
    Start-Process -FilePath "$env:WINDIR\System32\ctfmon.exe" -WindowStyle Hidden
    Start-Sleep -Seconds 3
} catch {
    "Not run. $_" | Add-Content $record -Encoding utf8
    throw
}
Get-Content $record
python -m tools.assistive.input_methods --languages $Language
exit $LASTEXITCODE
