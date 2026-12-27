<#
.SYNOPSIS
    Install boot-switcher as an elevated on-logon Scheduled Task.

.DESCRIPTION
    Firmware writes need an elevated token, so launching from the Startup
    folder would show a UAC prompt at every logon. This registers a
    Scheduled Task that starts the exe elevated at logon instead -- no
    prompt, no installer. Run from an elevated PowerShell.

    Re-running replaces the existing task. -Uninstall removes the task
    (the exe itself is left in place).

.EXAMPLE
    # From the folder containing both the .ps1 and boot-switcher-windows-x86_64.exe:
    .\Install-BootSwitcher.ps1

.EXAMPLE
    .\Install-BootSwitcher.ps1 -ExePath 'C:\Tools\boot-switcher-windows-x86_64.exe'

.EXAMPLE
    .\Install-BootSwitcher.ps1 -Uninstall
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [string]$ExePath,
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$TaskName = 'Boot Switcher'

# Scheduled Tasks with /rl highest must be created from an elevated session.
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this script from an elevated PowerShell (Run as administrator).'
}

if ($Uninstall) {
    if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) {
        if ($PSCmdlet.ShouldProcess($TaskName, 'Remove scheduled task')) {
            Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false
            Write-Host "Removed scheduled task '$TaskName'."
        }
    } else {
        Write-Host "No scheduled task '$TaskName' found; nothing to do."
    }
    return
}

if (-not $ExePath) {
    $candidates = @(
        (Join-Path $PSScriptRoot 'boot-switcher-windows-x86_64.exe'),
        (Join-Path (Get-Location) 'boot-switcher-windows-x86_64.exe'),
        (Join-Path $env:USERPROFILE 'Downloads\boot-switcher-windows-x86_64.exe')
    )
    $ExePath = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $ExePath) {
    throw 'Could not locate boot-switcher-windows-x86_64.exe. Pass -ExePath <path to the exe>.'
}
$ExePath = (Resolve-Path $ExePath).Path

if ($PSCmdlet.ShouldProcess($ExePath, "Register scheduled task '$TaskName' (elevated, at logon)")) {
    if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) {
        Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false
    }
    $action = New-ScheduledTaskAction -Execute $ExePath
    # Domain-qualify the identity: bare $env:USERNAME is ambiguous on
    # multi-domain machines and can fail principal creation.
    $userId = if ($env:USERDOMAIN) { "$env:USERDOMAIN\$env:USERNAME" } else { $env:USERNAME }
    $trigger = New-ScheduledTaskTrigger -AtLogon -User $userId
    $taskPrincipal = New-ScheduledTaskPrincipal -UserId $userId -LogonType Interactive -RunLevel Highest
    # ExecutionTimeLimit 0 = no limit: the tray runs for the whole session.
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0
    Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger `
        -Principal $taskPrincipal -Settings $settings -Force | Out-Null
    Write-Host "Installed '$TaskName': starts elevated at logon from $ExePath"
    Write-Host 'Uninstall with: .\Install-BootSwitcher.ps1 -Uninstall'
}
