# Try the language capabilities supplied by this Windows image.
param([ValidateSet('ja-JP', 'zh-CN')][string]$Language)
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires a hosted runner' }
$record = "out/results/$Language.txt"
$capability = "Language.Basic~~~$Language~0.0.1.0"
try {
    $state = (Get-WindowsCapability -Online -Name $capability).State
    "Windows $([Environment]::OSVersion.Version) $capability $state" | Set-Content $record -Encoding utf8
    if ($state -ne 'Installed') {
        $result = Add-WindowsCapability -Online -Name $capability
        "Restart needed $($result.RestartNeeded)" | Add-Content $record
        if ($result.RestartNeeded) { throw 'Installation requires a restart' }
    }
    $languages = New-WinUserLanguageList $Language
    $languages.Add('en-US')
    Set-WinUserLanguageList $languages -Force
    $languageInfo = Get-WinUserLanguageList | Where-Object LanguageTag -eq $Language
    $tips = @($languageInfo.InputMethodTips)
    "Input methods $tips" | Add-Content $record
    if (-not $tips[0]) { throw "No input method for $Language" }
    Set-WinDefaultInputMethodOverride -InputTip $tips[0]
    Start-Process -FilePath "$env:WINDIR\System32\ctfmon.exe" -WindowStyle Hidden
    Start-Sleep -Seconds 3
} catch {
    "Not run. $_" | Add-Content $record
    throw
}
Get-Content $record
python -m tools.assistive.input_methods --languages $Language
exit $LASTEXITCODE
