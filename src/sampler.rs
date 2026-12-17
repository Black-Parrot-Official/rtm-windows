use anyhow::{anyhow, Result};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_TABLE2, MIB_IF_ROW2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

#[derive(Default, Clone, Copy)]
pub struct Sample {
    pub rx: u64,
    pub tx: u64,
}

pub fn sample() -> Result<Sample> {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        let err = GetIfTable2(&mut table);
        if err.0 != 0 || table.is_null() {
            return Err(anyhow!("GetIfTable2 failed: {}", err.0));
        }
        let n = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts(
            (*table).Table.as_ptr() as *const MIB_IF_ROW2,
            n,
        );
        let mut s = Sample::default();
        for r in rows {
            if r.OperStatus != IfOperStatusUp { continue; }
            // Only physical hardware adapters. Bit 0 of InterfaceAndOperStatusFlags
            // is HardwareInterface — excludes Hyper-V vSwitches, WSL, VPN, loopback,
            // and other pseudo-interfaces that mirror real traffic (the usual cause
            // of inflated totals).
            if r.InterfaceAndOperStatusFlags._bitfield & 0x01 == 0 { continue; }
            s.rx = s.rx.wrapping_add(r.InOctets);
            s.tx = s.tx.wrapping_add(r.OutOctets);
        }
        FreeMibTable(table as *mut _);
        Ok(s)
    }
}

pub fn fmt_rate(bytes_per_sec: u64) -> String {
    let b = bytes_per_sec as f64;
    if b < 1024.0 { format!("{:.0} B/s", b) }
    else if b < 1024.0 * 1024.0 { format!("{:.1} KB/s", b / 1024.0) }
    else if b < 1024.0 * 1024.0 * 1024.0 { format!("{:.2} MB/s", b / 1024.0 / 1024.0) }
    else { format!("{:.2} GB/s", b / 1024.0 / 1024.0 / 1024.0) }
}

pub fn fmt_bytes(bytes: u64) -> String {
    let b = bytes as f64;
    if b < 1024.0 { format!("{:.0} B", b) }
    else if b < 1024.0 * 1024.0 { format!("{:.1} KB", b / 1024.0) }
    else if b < 1024.0 * 1024.0 * 1024.0 { format!("{:.2} MB", b / 1024.0 / 1024.0) }
    else { format!("{:.3} GB", b / 1024.0 / 1024.0 / 1024.0) }
}
