# Dot-sourced by every script of the kit that talks to an installed
# Arborclone by its default name, or installs, starts or stops one (D-097).
#
# An installed copy on a person's own computer is theirs: these scripts run
# in the test machine, or on GitHub's machines, and stop with an error
# anywhere else. Both are virtual machines, which Windows says about itself;
# an account name or an environment variable could be the same at home.
function Get-NotTestMachine {
    param($System = (Get-CimInstance Win32_ComputerSystem))
    if ("$($System.Model)" -eq 'Virtual Machine' -or "$($System.Model)" -like '*Virtual*Platform*') { return $null }
    "this script uses the installed Arborclone, and this is not the test machine (it is a '$($System.Model)'). It runs only there: start it with scripts\retest\vm-run.ps1. Nothing was started or connected to."
}
function Assert-TestMachine {
    $why = Get-NotTestMachine
    if ($why) { throw $why }
}
