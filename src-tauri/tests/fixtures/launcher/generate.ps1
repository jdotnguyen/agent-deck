# Runs the launcher's own functions on cases.json and the recorded replies, and
# writes what they give to expected.json, which the Rust tests compare against.
# Run it again after changing the cases:
#   powershell -NoProfile -ExecutionPolicy Bypass -File generate.ps1
# Keep it ASCII: Windows PowerShell 5.1 misreads UTF-8 without a BOM.
param([string]$Launcher = (Join-Path $env:USERPROFILE 'Documents\Git\graphql-react'))
$ErrorActionPreference = 'Stop'

$wanted = 'Get-Now', 'Format-Span', 'New-Limit', 'ConvertFrom-ResetText', 'Start-UsageFetch', 'Initialize-Models',
    'Get-HeadlineLimits', 'Get-LiveUsed', 'Get-BestAgent', 'Test-SafeName', 'Get-CodexModels', 'Start-ModelFetch',
    'Get-Choices', 'Get-LowLimits', 'Get-Alternative'
foreach ($file in 'ai-launcher.ps1', 'ai-launcher.extras.ps1') {
    $ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $Launcher $file), [ref]$null, [ref]$null)
    foreach ($f in $ast.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] }, $true)) {
        if ($wanted -contains $f.Name) { Invoke-Expression $f.Extent.Text }
    }
}

$utf8 = New-Object Text.UTF8Encoding $false
function Read-Utf8([string]$Name) { [IO.File]::ReadAllText((Join-Path $PSScriptRoot $Name), $utf8) }
$G = @{ Mid = [string][char]0x00B7; Star = [string][char]0x2605 }
$cases = Read-Utf8 'cases.json' | ConvertFrom-Json
$Agents = @(
    @{ Id = 'claude'; Installed = $true; Model = ''; Usage = $null; Pick = $null }
    @{ Id = 'codex'; Installed = $true; Model = ''; Usage = $null; Pick = $null }
    @{ Id = 'agy'; Installed = $true; Model = ''; Usage = $null; Pick = $null }
)
$names = @{ claude = 'claude'; codex = 'codex'; agy = 'antigravity' }

# ---- parsers, on the recorded replies
$replies = @{ 'usage-claude' = 'claude.json'; 'usage-codex' = 'codex-app-server.jsonl'; 'usage-agy' = 'antigravity.json' }
$parsed = [ordered]@{}
function Start-Tool([string]$Key, [string]$Exe, [string]$Arguments, [scriptblock]$Done, [string]$Dir, [switch]$Rpc) {
    if ($Key -eq 'models-agy') { & $Done (Read-Utf8 '..\usage\antigravity-models.txt') $null; return }
    $text = Read-Utf8 "..\usage\$($replies[$Key])"
    if ($Rpc) {
        $messages = $text -split "`n" | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json }
        $text = ($messages | Where-Object { $_.id -eq 2 }).result
    }
    & $Done $text $null
}
function Set-Usage($Agent, $Limits, $Extra) {
    $parsed[$names[$Agent.Id]] = [ordered]@{
        limits = @($Limits | ForEach-Object { [ordered]@{ group = $_.group; label = $_.label; used = $_.used; reset = $_.reset; minutes = $_.mins; note = $_.note } })
        extra = @($Extra | Where-Object { $_ })
    }
}
# Claude Code's reset times are local and depend on today; the cases below check them.
Start-UsageFetch

# ---- reset times, with a fixed clock; results are wall-clock seconds
function Get-Date {
    param($Year, $Month, $Day, $Hour, $Minute, $Second)
    if (-not $PSBoundParameters.Count) { return $script:Now }
    Microsoft.PowerShell.Utility\Get-Date @PSBoundParameters
}
$resets = @(foreach ($case in $cases.resets) {
        $script:Now = [datetime]::SpecifyKind([datetime]::ParseExact($case.now, 's', $null), 'Local')
        $wall = 0
        try {
            $epoch = ConvertFrom-ResetText $case.text
            if ($epoch) {
                $local = [DateTimeOffset]::FromUnixTimeSeconds($epoch).LocalDateTime
                $wall = [long][Math]::Floor(($local - [datetime]'1970-01-01').TotalSeconds)
            }
        }
        catch { }
        $wall
    })
Remove-Item function:Get-Date

# ---- models and efforts, with home\ as the user's folder
$realHome = $env:USERPROFILE
$env:USERPROFILE = Join-Path $PSScriptRoot 'home'
Initialize-Models
$AgyModels = @()
Start-ModelFetch
$CodexModels = $null
$efforts = [ordered]@{}
foreach ($pick in $cases.picks) {
    $Agents[1].Pick = @{ model = $pick }
    $key = 'default'; if ($pick) { $key = $pick }
    $efforts[$key] = @(Get-Choices $Agents[1] 'effort' | Where-Object { $_ })
}
$models = [ordered]@{
    claude = @(Get-Choices $Agents[0] 'model' | Where-Object { $_ })
    claudeEfforts = @(Get-Choices $Agents[0] 'effort' | Where-Object { $_ })
    codex = @(Get-Choices $Agents[1] 'model' | Where-Object { $_ })
    codexEfforts = $efforts
    antigravity = @($AgyModels | ForEach-Object { [ordered]@{ id = $_.id; name = $_.name } })
    defaults = [ordered]@{ claude = $Agents[0].Model; codex = ($Agents[1].Model -split ' / ')[0]; antigravity = $Agents[2].Model }
}
$env:USERPROFILE = $realHome

# ---- rules
function Get-Key($Limit) { "$($Limit.group)|$($Limit.label)" }
$rules = @(foreach ($case in $cases.rules) {
        $LowQuota = $case.threshold
        $now = Get-Now
        foreach ($a in $Agents) {
            $in = $case.agents.($names[$a.Id])
            $a.Installed = [bool]$in.installed
            $a.Model = [string]$in.defaultModel
            $a.Pick = @{ model = [string]$in.picked }
            $a.Usage = $null
            if ($null -ne $in.limits) {
                $a.Usage = @{ limits = @($in.limits | ForEach-Object {
                            $reset = 0; if ($null -ne $_.resetIn) { $reset = $now + $_.resetIn }
                            New-Limit $_.group $_.label $_.used $reset $_.minutes
                        }) }
            }
        }
        $out = [ordered]@{ name = $case.name; best = $null; agents = [ordered]@{} }
        $best = Get-BestAgent
        if ($best) { $out.best = $names[$best] }
        for ($i = 0; $i -lt 3; $i++) {
            $a = $Agents[$i]
            $other = Get-Alternative $i
            $to = $null; if ($other -ge 0) { $to = $names[$Agents[$other].Id] }
            $out.agents[$names[$a.Id]] = [ordered]@{
                headline = @(Get-HeadlineLimits $a | ForEach-Object { Get-Key $_ })
                low = @(Get-LowLimits $a | ForEach-Object { Get-Key $_ })
                alternative = $to
            }
        }
        $out
    })

$result = [ordered]@{ parsed = $parsed; resets = $resets; models = $models; rules = $rules }
$json = ($result | ConvertTo-Json -Depth 8) -replace "`r`n", "`n"
[IO.File]::WriteAllText((Join-Path $PSScriptRoot 'expected.json'), "$json`n", $utf8)
"wrote expected.json: $($rules.Count) rule cases, $($resets.Count) reset cases"
