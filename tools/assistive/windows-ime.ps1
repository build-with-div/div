# One bounded phase. The supervisor retains the evidence on timeout.
param([ValidateSet('ja-JP', 'zh-CN')][string]$Language,
      [ValidateSet('before','install','after','profile')][string]$Phase)
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires a hosted runner' }
$record = "out/results/$Language.txt"
. "$PSScriptRoot/windows-language.ps1"
switch ($Phase) {
    'before' {
        "Windows $([Environment]::OSVersion.Version)" | Add-Content $record -Encoding utf8
        $null = Write-LanguageCapabilities $Language 'Before' $record
    }
    'install' { Install-BasicLanguage $Language $record }
    'after' {
        $after = Write-LanguageCapabilities $Language 'After' $record
        $name = "Language.Basic~~~$Language~0.0.1.0"
        if (($after | Where-Object Name -eq $name).State -ne 'Installed') {
            throw "$name is not installed"
        }
    }
    'profile' {
        Set-InputLanguage $Language $record
        Start-Process -FilePath "$env:WINDIR\System32\ctfmon.exe" -WindowStyle Hidden
        Start-Sleep -Seconds 3
    }
}
