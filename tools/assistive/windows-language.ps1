# The client runner is disposable. Report every language feature, install
# only the basic one, and preserve the two snapshots even on a failed install.
function Write-LanguageCapabilities([string]$Tag, [string]$Stage, [string]$LogPath) {
    $features = Get-WindowsCapability -Online -Name "Language*$Tag*"
    $lines = @("$Stage language capabilities for $Tag") + @(
        $features | ForEach-Object { "$($_.Name) $($_.State)" }
    )
    $lines | Add-Content -LiteralPath $LogPath -Encoding utf8
    $lines | ForEach-Object { Write-Host $_ }
    return $features
}

function Install-BasicLanguage([string]$Tag, [string]$LogPath) {
    $name = "Language.Basic~~~$Tag~0.0.1.0"
    $before = Write-LanguageCapabilities $Tag 'Before' $LogPath
    try {
        $basic = $before | Where-Object Name -eq $name
        if (-not $basic) { throw "The image does not offer $name" }
        if ($basic.State -eq 'NotPresent') {
            $result = Add-WindowsCapability -Online -Name $name
            "Restart needed $($result.RestartNeeded)" | Add-Content -LiteralPath $LogPath -Encoding utf8
            if ($result.RestartNeeded) { throw 'Installation requires a restart' }
        }
    } finally {
        $after = Write-LanguageCapabilities $Tag 'After' $LogPath
    }
    if (($after | Where-Object Name -eq $name).State -ne 'Installed') {
        throw "$name is not installed"
    }
}

function Set-InputLanguage([string]$Tag, [string]$LogPath) {
    $microsoft = @{
        'ja-JP' = '0411:{03B5835F-F03C-411B-9CE2-AA23E1171E36}{A76C93D9-5523-4E90-AAFA-4DB112F9AC76}'
        'zh-CN' = '0804:{81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E}{FA550B04-5AD7-411F-A5AC-CA038EC515D7}'
    }
    # An entry without a keyboard may disappear when the list is applied.
    # Keep English first so switching the display language needs no sign-in.
    $languages = New-WinUserLanguageList 'en-US'
    $languages.Add($Tag)
    $tip = $microsoft[$Tag]
    if ($languages[1].InputMethodTips -notcontains $tip) {
        "Adding Microsoft profile $tip before applying the language list" | Add-Content -LiteralPath $LogPath -Encoding utf8
        $languages[1].InputMethodTips.Add($tip)
    }
    Set-WinUserLanguageList -LanguageList $languages -Force
    "Selecting $tip" | Add-Content -LiteralPath $LogPath -Encoding utf8
    Set-WinDefaultInputMethodOverride -InputTip $tip
    for ($i = 0; $i -lt 10; $i++) {
        $actual = Get-WinUserLanguageList
        if (($actual | Where-Object LanguageTag -eq $Tag).InputMethodTips -contains $tip) { break }
        Start-Sleep -Seconds 1
    }
    $actual | ForEach-Object {
        "$($_.LanguageTag) $($_.InputMethodTips -join ', ')" | Add-Content -LiteralPath $LogPath -Encoding utf8
    }
    # The trial verifies the layout on the focused demo thread independently.
    Get-WinDefaultInputMethodOverride | Out-String | Add-Content -LiteralPath $LogPath -Encoding utf8
}
