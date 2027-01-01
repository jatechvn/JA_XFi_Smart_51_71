# Decides whether the VM test kit may run. The kit rewrites audio Registry keys, so it
# has to refuse every real PC, above all one that has a real X-Fi.

function Get-MachineFacts {
    $computer = Get-CimInstance -ClassName Win32_ComputerSystem -ErrorAction Stop
    $cards = @(Get-CimInstance -ClassName Win32_PnPEntity -Filter "PNPDeviceID LIKE '%VEN_1102&DEV_000B%'" -ErrorAction Stop)
    return [PSCustomObject]@{
        Manufacturer = "$($computer.Manufacturer)".Trim()
        Model        = "$($computer.Model)".Trim()
        HasRealXFi   = $cards.Count -gt 0
    }
}

function Get-VmRefusal {
    # Returns why the kit must not run here, or $null. HypervisorPresent is no use for
    # this: Windows also reports it on a real PC that has Hyper-V or VBS turned on.
    param([Parameter(Mandatory = $true)]$Facts)
    if ($Facts.HasRealXFi) { return "a real Creative SB X-Fi is connected" }
    $knownVms = @(
        @{ Manufacturer = "innotek GmbH"; Model = "VirtualBox" }
        @{ Manufacturer = "VMware, Inc."; Model = "VMware*" }
        @{ Manufacturer = "Microsoft Corporation"; Model = "Virtual Machine" }
        @{ Manufacturer = "QEMU"; Model = "*" }
    )
    foreach ($vm in $knownVms) {
        if ($Facts.Manufacturer -eq $vm.Manufacturer -and $Facts.Model -like $vm.Model) { return $null }
    }
    return "'$($Facts.Manufacturer) $($Facts.Model)' is not a known virtual machine"
}

function Assert-IsTestVm {
    $refusal = Get-VmRefusal -Facts (Get-MachineFacts)
    if ($refusal) { throw "This kit only runs in a virtual machine: $refusal. Nothing was changed." }
}
