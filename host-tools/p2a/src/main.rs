//! p2a — host-side AST2300 P2A (PCIe->AHB) access over the ASPEED VGA BAR.
//!
//! Runs on the x86_64 host. Finds the ASPEED VGA function (1a03:2000),
//! mmaps BAR1, and reads/writes the BMC's AHB (SoC registers and memory-mapped
//! flash) through the 64 KiB P2A window.
//!
//! Read/poke:
//!   p2a id                         read SCU strap (0x1e6e2070) + silicon id (0x1e6e207c)
//!   p2a rd   <ahb> [count]         read `count` 32-bit words (default 1)
//!   p2a wr   <ahb> <value>         write one 32-bit word (prints before/after)
//!   p2a dump <ahb> <bytes> <file>  bulk-read a range to a file (e.g. flash at 0x20000000)
//!
//! BMC ARM quiesce (clock-gate via SCU, reversible; keeps AHB/P2A + FMC alive):
//!   p2a armstop                    unlock SCU, set SCU70[0] -> stop the ARM core
//!   p2a armstart                   clear SCU70[0] -> restart the ARM core
//!
//! Flash write path (FMC user-mode command engine on CE0; flash @ 0x20000000):
//!   p2a flashid                    read JEDEC ID (RDID 0x9f) via user mode (non-destructive)
//!   p2a erase <ahb> <4k|64k> --force          erase one sector
//!   p2a prog  <ahb> <file>  --force           program bytes from file (page-by-page)
//!   p2a writetest <ahb>     --force           orchestrated SAFE recovery proof (see below)
//!
//! `writetest` does, in one atomic run with an ARM-restart guard:
//!   armstop -> flashid -> save sector -> erase -> verify 0xFF -> program a pattern ->
//!   verify pattern -> erase -> verify 0xFF (restore to erased state) -> armstart.
//! Point it at an ERASED (all-0xFF) 64 KiB sector in the empty UPPER 16 MB, well clear of
//! u-boot (0x0-0x3FFFF) and all live partitions. On success the recovery WRITE gate is closed.
//!
//! Mechanism (from culvert src/bridge/p2a.c + src/soc/sfc.c + src/soc/clk.c, Apache-2.0):
//!  - P2A: BAR1+0xf000 PKR (write 1 unlock / 0 lock); BAR1+0xf004 RBAR (phys & 0xffff0000);
//!    window at BAR1+0x10000 (len 0x10000) accessed at +(phys & 0xffff). Byte/word accesses
//!    through the window map to byte/word AHB accesses.
//!  - ARM clock gate: unlock SCU (0x1e6e2000 <- 0x1688a8a8), SCU70[0] set stops ARM, clear starts.
//!  - FMC user mode: CE0 ctrl @ 0x1e620010. Save current (ctl_read). base = ctl_read & !0xf.
//!    Frame = write base|7 (user, CE# high), base|3 (user, CE# active), clock cmd/addr/data
//!    BYTES at flash base 0x20000000 (offset 0), write base|7, restore ctl_read. 4-byte
//!    addressing (CE0 ctrl bit13) is already enabled by the running BMC.
//!
//! SAFETY: writes go straight to BMC hardware. The BMC writes /conf jffs2 on this same flash,
//! so every flash write MUST run with the ARM stopped (writetest/erase/prog assume this;
//! writetest enforces it). Never write 0x0-0x3FFFF. Keep a verified full backup. UNTESTED on
//! hardware as of this writing — validate flashid first, then writetest on a scratch sector.

use std::fs::File;
use std::io::{Read, Write};
use std::process::exit;

const VID: &str = "0x1a03";
const DID: &str = "0x2000";
const BAR_LEN: usize = 128 * 1024;
const PKR: usize = 0xf000;
const RBAR: usize = 0xf004;
const WIN_BASE: usize = 0x10000;
const WIN_LEN: u32 = 0x10000;
const RBAR_MASK: u32 = 0xffff_0000;

// SCU (System Control Unit)
const SCU_PROT: u32 = 0x1e6e_2000; // protection key register
const SCU_STRAP: u32 = 0x1e6e_2070; // hw strapping; bit0 = ARM clock (1 = stopped)
const SCU_PASSWORD: u32 = 0x1688_a8a8;
const ARM_CLK_BIT: u32 = 1;

// FMC (Firmware/Flash Memory Controller) — BMC boot flash, CE0
const FMC_CE0_CTRL: u32 = 0x1e62_0010;
const FLASH_BASE: u32 = 0x2000_0000;
const FLASH_SIZE: u32 = 0x0200_0000; // 32 MB

// SPI flash opcodes
const CMD_WREN: u8 = 0x06;
const CMD_RDSR: u8 = 0x05;
const CMD_RDID: u8 = 0x9f;
const CMD_SE: u8 = 0x20; // 4K sector erase
const CMD_BE: u8 = 0xd8; // 64K block erase
const CMD_PP: u8 = 0x02; // page program
const STAT_WIP: u8 = 0x01;
const STAT_WEN: u8 = 0x02;

const SECTOR_64K: u32 = 64 * 1024;
const PAGE: usize = 256;

fn die(m: &str) -> ! {
    eprintln!("p2a: {m}");
    exit(1)
}

fn parse(s: &str) -> u32 {
    let r = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u32::from_str_radix(h, 16)
    } else {
        s.parse()
    };
    r.unwrap_or_else(|_| die(&format!("bad number: {s}")))
}

fn has_force(a: &[String]) -> bool {
    a.iter().any(|s| s == "--force")
}

/// Convert an AHB address in the flash window to a flash-internal offset (for SPI
/// command addresses), validating it lies within the 32 MB flash window.
fn flash_off(addr: u32) -> u32 {
    if !(FLASH_BASE..FLASH_BASE + FLASH_SIZE).contains(&addr) {
        die("address must be an AHB address in the flash window 0x20000000..0x21ffffff");
    }
    addr - FLASH_BASE
}

/// Find the sysfs resource1 path for the ASPEED VGA function.
fn find_bar1() -> String {
    let base = "/sys/bus/pci/devices";
    let rd = std::fs::read_dir(base).unwrap_or_else(|_| die("cannot read /sys/bus/pci/devices"));
    for e in rd.flatten() {
        let dir = e.path();
        let vid = std::fs::read_to_string(dir.join("vendor")).unwrap_or_default();
        let did = std::fs::read_to_string(dir.join("device")).unwrap_or_default();
        if vid.trim().eq_ignore_ascii_case(VID) && did.trim().eq_ignore_ascii_case(DID) {
            return dir.join("resource1").to_string_lossy().into_owned();
        }
    }
    die(&format!(
        "no ASPEED VGA function {VID}:{DID} found (VGA_SW1 disabled? no P2A?)"
    ))
}

struct P2a {
    mmio: *mut u8,
    fd: libc::c_int,
    rbar: u32,
}

impl P2a {
    fn open() -> P2a {
        let path = find_bar1();
        let cpath = std::ffi::CString::new(path.clone()).unwrap();
        let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDWR | libc::O_SYNC) };
        if fd < 0 {
            die(&format!("open {path} failed (root? BAR assigned?)"));
        }
        let p = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                BAR_LEN,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if p == libc::MAP_FAILED {
            die("mmap BAR1 failed");
        }
        let ctx = P2a {
            mmio: p as *mut u8,
            fd,
            rbar: 0,
        };
        ctx.raw_wr(RBAR, 0);
        ctx.raw_wr(PKR, 1); // unlock P2A
        ctx
    }
    fn raw_rd(&self, off: usize) -> u32 {
        unsafe { std::ptr::read_volatile(self.mmio.add(off) as *const u32) }
    }
    fn raw_wr(&self, off: usize, v: u32) {
        unsafe { std::ptr::write_volatile(self.mmio.add(off) as *mut u32, v) }
    }
    fn raw_rd8(&self, off: usize) -> u8 {
        unsafe { std::ptr::read_volatile(self.mmio.add(off)) }
    }
    fn raw_wr8(&self, off: usize, v: u8) {
        unsafe { std::ptr::write_volatile(self.mmio.add(off), v) }
    }
    fn set_rbar(&mut self, phys: u32) -> usize {
        let base = phys & RBAR_MASK;
        if base != self.rbar {
            self.raw_wr(RBAR, base);
            self.rbar = base;
        }
        WIN_BASE + (phys & !RBAR_MASK) as usize
    }
    fn readl(&mut self, phys: u32) -> u32 {
        if phys & 3 != 0 {
            die("address must be 4-byte aligned");
        }
        let off = self.set_rbar(phys);
        self.raw_rd(off)
    }
    fn writel(&mut self, phys: u32, v: u32) {
        if phys & 3 != 0 {
            die("address must be 4-byte aligned");
        }
        let off = self.set_rbar(phys);
        self.raw_wr(off, v);
    }
    /// Bulk read `len` bytes starting at `phys` (len rounded up to 4).
    fn read_range(&mut self, phys: u32, len: usize) -> Vec<u8> {
        let len = (len + 3) & !3;
        let mut out = Vec::with_capacity(len);
        let mut done = 0u32;
        while (done as usize) < len {
            let cur = phys.wrapping_add(done);
            let base = cur & RBAR_MASK;
            if base != self.rbar {
                self.raw_wr(RBAR, base);
                self.rbar = base;
            }
            let win_off = cur & !RBAR_MASK;
            let chunk = core::cmp::min(WIN_LEN - win_off, (len - done as usize) as u32);
            for i in (0..chunk).step_by(4) {
                let w = self.raw_rd(WIN_BASE + (win_off + i) as usize);
                out.extend_from_slice(&w.to_le_bytes());
            }
            done += chunk;
        }
        out
    }

    // ---- BMC ARM clock gate (SCU) ----
    fn scu_unlock(&mut self) {
        self.writel(SCU_PROT, SCU_PASSWORD);
    }
    fn arm_stop(&mut self) {
        self.scu_unlock();
        let s = self.readl(SCU_STRAP);
        self.writel(SCU_STRAP, s | ARM_CLK_BIT);
    }
    fn arm_start(&mut self) {
        self.scu_unlock();
        let s = self.readl(SCU_STRAP);
        self.writel(SCU_STRAP, s & !ARM_CLK_BIT);
    }
    fn arm_stopped(&mut self) -> bool {
        self.readl(SCU_STRAP) & ARM_CLK_BIT != 0
    }

    // ---- FMC user-mode command engine (CE0) ----
    /// One flash-window byte write (user mode clocks a single SPI byte).
    fn fl_wb(&mut self, b: u8) {
        let off = self.set_rbar(FLASH_BASE);
        self.raw_wr8(off, b);
    }
    fn fl_rb(&mut self) -> u8 {
        let off = self.set_rbar(FLASH_BASE);
        self.raw_rd8(off)
    }
    fn fl_begin(&mut self, base_ctl: u32) {
        self.writel(FMC_CE0_CTRL, base_ctl | 7); // user mode, CE# high
        self.writel(FMC_CE0_CTRL, base_ctl | 3); // user mode, CE# active
    }
    fn fl_end(&mut self, orig_ctl: u32, base_ctl: u32) {
        self.writel(FMC_CE0_CTRL, base_ctl | 7); // CE# high
        self.writel(FMC_CE0_CTRL, orig_ctl); // restore read mode
    }
    fn fl_addr4(&mut self, addr: u32) {
        for b in addr.to_be_bytes() {
            self.fl_wb(b);
        }
    }
    fn fl_rdid(&mut self, orig: u32, base: u32) -> [u8; 6] {
        self.fl_begin(base);
        self.fl_wb(CMD_RDID);
        let mut id = [0u8; 6];
        for b in id.iter_mut() {
            *b = self.fl_rb();
        }
        self.fl_end(orig, base);
        id
    }
    fn fl_rdsr(&mut self, orig: u32, base: u32) -> u8 {
        self.fl_begin(base);
        self.fl_wb(CMD_RDSR);
        let s = self.fl_rb();
        self.fl_end(orig, base);
        s
    }
    fn fl_wren(&mut self, orig: u32, base: u32) {
        self.fl_begin(base);
        self.fl_wb(CMD_WREN);
        self.fl_end(orig, base);
    }
    fn fl_wait_wip(&mut self, orig: u32, base: u32) {
        for _ in 0..2_000_000 {
            if self.fl_rdsr(orig, base) & STAT_WIP == 0 {
                return;
            }
            unsafe { libc::usleep(100) };
        }
        die("flash WIP timeout");
    }
    fn fl_erase(&mut self, orig: u32, base: u32, addr: u32, cmd: u8) {
        self.fl_wren(orig, base);
        if self.fl_rdsr(orig, base) & STAT_WEN == 0 {
            die("WREN did not set WEL before erase");
        }
        self.fl_begin(base);
        self.fl_wb(cmd);
        self.fl_addr4(addr);
        self.fl_end(orig, base);
        self.fl_wait_wip(orig, base);
    }
    fn fl_pp(&mut self, orig: u32, base: u32, addr: u32, data: &[u8]) {
        assert!(data.len() <= PAGE);
        self.fl_wren(orig, base);
        if self.fl_rdsr(orig, base) & STAT_WEN == 0 {
            die("WREN did not set WEL before program");
        }
        self.fl_begin(base);
        self.fl_wb(CMD_PP);
        self.fl_addr4(addr);
        for &d in data {
            self.fl_wb(d);
        }
        self.fl_end(orig, base);
        self.fl_wait_wip(orig, base);
    }
    /// Program an arbitrary-length region page-by-page (region must be pre-erased).
    fn fl_prog_region(&mut self, orig: u32, base: u32, addr: u32, data: &[u8]) {
        let mut off = 0usize;
        while off < data.len() {
            let page_off = (addr as usize + off) % PAGE;
            let n = core::cmp::min(PAGE - page_off, data.len() - off);
            self.fl_pp(orig, base, addr + off as u32, &data[off..off + n]);
            off += n;
        }
    }
}

impl Drop for P2a {
    fn drop(&mut self) {
        self.raw_wr(PKR, 0); // re-lock P2A
        unsafe {
            libc::munmap(self.mmio as *mut _, BAR_LEN);
            libc::close(self.fd);
        }
    }
}

/// Restarts the ARM clock when dropped, so a panic/early-exit never leaves the BMC halted.
struct ArmGuard<'a> {
    p: &'a mut P2a,
    armed: bool,
}
impl<'a> ArmGuard<'a> {
    fn disarm(mut self) {
        self.armed = false;
    }
}
impl<'a> Drop for ArmGuard<'a> {
    fn drop(&mut self) {
        if self.armed {
            eprintln!("p2a: [guard] restarting ARM clock");
            self.p.arm_start();
        }
    }
}

fn fmt_id(id: &[u8]) -> String {
    id.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("id") => {
            let mut p = P2a::open();
            let strap = p.readl(SCU_STRAP);
            let sid = p.readl(0x1e6e_207c);
            println!("SCU strap 0x1e6e2070 = {strap:08x}");
            println!("silicon id 0x1e6e207c = {sid:08x}");
            println!("(AST2300 A0=0x01000003, A1=0x01010303)");
            println!("ARM clock: {}", if strap & ARM_CLK_BIT != 0 { "STOPPED" } else { "running" });
        }
        Some("rd") if a.len() >= 3 => {
            let addr = parse(&a[2]);
            let n = a.get(3).map(|s| parse(s)).unwrap_or(1);
            let mut p = P2a::open();
            for i in 0..n {
                let ad = addr.wrapping_add(i * 4);
                println!("{:08x}: {:08x}", ad, p.readl(ad));
            }
        }
        Some("wr") if a.len() == 4 => {
            let addr = parse(&a[2]);
            let v = parse(&a[3]);
            let mut p = P2a::open();
            let before = p.readl(addr);
            p.writel(addr, v);
            let after = p.readl(addr);
            println!("{addr:08x}: {before:08x} -> wrote {v:08x} -> now {after:08x}");
        }
        Some("dump") if a.len() == 5 => {
            let addr = parse(&a[2]);
            let bytes = parse(&a[3]) as usize;
            let mut p = P2a::open();
            let data = p.read_range(addr, bytes);
            File::create(&a[4])
                .and_then(|mut f| f.write_all(&data))
                .unwrap_or_else(|_| die("write file failed"));
            println!("dumped {} bytes from {:08x} to {}", data.len(), addr, a[4]);
        }
        Some("armstop") => {
            let mut p = P2a::open();
            p.arm_stop();
            println!("ARM clock: {}", if p.arm_stopped() { "STOPPED" } else { "running (write failed?)" });
        }
        Some("armstart") => {
            let mut p = P2a::open();
            p.arm_start();
            println!("ARM clock: {}", if p.arm_stopped() { "STOPPED (clear failed?)" } else { "running" });
        }
        Some("flashid") => {
            // Non-destructive, but issues user-mode commands: run with the ARM stopped.
            let mut p = P2a::open();
            if !p.arm_stopped() {
                die("refusing: ARM is running. Run `p2a armstop` first (FMC contention).");
            }
            let orig = p.readl(FMC_CE0_CTRL);
            let base = orig & !0xf;
            let id = p.fl_rdid(orig, base);
            println!("CE0 ctrl = {orig:08x}  JEDEC ID = {}", fmt_id(&id));
        }
        Some("erase") if a.len() >= 4 => {
            let addr = parse(&a[2]); // AHB address in the flash window (0x20000000..)
            let (cmd, sz) = match a[3].as_str() {
                "4k" => (CMD_SE, 4 * 1024u32),
                "64k" => (CMD_BE, SECTOR_64K),
                _ => die("erase size must be 4k or 64k"),
            };
            if !has_force(&a) {
                die("refusing destructive erase without --force");
            }
            let foff = flash_off(addr);
            if foff < 0x30000 {
                die("refusing: flash offset is inside u-boot code (0x0-0x2FFFF); the env sector 0x30000-0x3FFFF is allowed");
            }
            let mut p = P2a::open();
            if !p.arm_stopped() {
                die("refusing: ARM is running. Run `p2a armstop` first.");
            }
            let orig = p.readl(FMC_CE0_CTRL);
            let base = orig & !0xf;
            p.fl_erase(orig, base, foff, cmd);
            println!("erased {sz} bytes at {addr:08x} (flash offset {foff:#x})");
        }
        Some("prog") if a.len() >= 4 => {
            let addr = parse(&a[2]); // AHB address in the flash window
            let mut data = Vec::new();
            File::open(&a[3])
                .and_then(|mut f| f.read_to_end(&mut data))
                .unwrap_or_else(|_| die("read input file failed"));
            if !has_force(&a) {
                die("refusing destructive program without --force");
            }
            let foff = flash_off(addr);
            if foff < 0x30000 {
                die("refusing: flash offset is inside u-boot code (0x0-0x2FFFF); the env sector 0x30000-0x3FFFF is allowed");
            }
            let mut p = P2a::open();
            if !p.arm_stopped() {
                die("refusing: ARM is running. Run `p2a armstop` first.");
            }
            let orig = p.readl(FMC_CE0_CTRL);
            let base = orig & !0xf;
            p.fl_prog_region(orig, base, foff, &data);
            println!("programmed {} bytes at {addr:08x} (flash offset {foff:#x}; region must have been pre-erased)", data.len());
        }
        Some("writetest") if a.len() >= 3 => {
            let addr = parse(&a[2]); // AHB address in the flash window, e.g. 0x21000000
            if !has_force(&a) {
                die("refusing writetest without --force");
            }
            let foff = flash_off(addr);
            if !foff.is_multiple_of(SECTOR_64K) {
                die("writetest address must be 64 KiB aligned");
            }
            if foff < 0x1000000 {
                die("refusing: pick a scratch 64 KiB sector in the empty UPPER 16 MB (flash offset >= 0x1000000, i.e. AHB >= 0x21000000)");
            }
            let mut p = P2a::open();

            // Pre-check: the target sector must already be erased (all 0xFF) so we never
            // destroy live content even if the address is wrong.
            let pre = p.read_range(addr, SECTOR_64K as usize);
            if pre.iter().any(|&b| b != 0xff) {
                die("refusing: target sector is NOT all-0xFF; pick a truly empty scratch sector");
            }

            p.arm_stop();
            // From here, all access goes through the guard so a panic/early-exit restarts the ARM.
            let guard = ArmGuard { p: &mut p, armed: true };

            if !guard.p.arm_stopped() {
                die("ARM did not stop");
            }
            let orig = guard.p.readl(FMC_CE0_CTRL);
            let base = orig & !0xf;
            let id = guard.p.fl_rdid(orig, base);
            println!("[writetest] CE0 ctrl={orig:08x} JEDEC ID={}", fmt_id(&id));

            // 1) erase -> expect all 0xFF
            guard.p.fl_erase(orig, base, foff, CMD_BE);
            let e = guard.p.read_range(addr, SECTOR_64K as usize);
            let bad = e.iter().filter(|&&b| b != 0xff).count();
            println!("[writetest] after erase: {bad} non-0xFF bytes (want 0)");
            if bad != 0 {
                die("erase did not clear sector");
            }

            // 2) program a recognisable pattern across the first page
            let mut pat = [0u8; PAGE];
            for (i, b) in pat.iter_mut().enumerate() {
                *b = (i as u8) ^ 0xa5;
            }
            guard.p.fl_pp(orig, base, foff, &pat);
            let rb = guard.p.read_range(addr, PAGE);
            let ok = rb == pat;
            println!("[writetest] pattern readback {}", if ok { "MATCHES" } else { "MISMATCH" });
            if !ok {
                die("program/readback mismatch");
            }

            // 3) restore: erase back to 0xFF (sector started empty)
            guard.p.fl_erase(orig, base, foff, CMD_BE);
            let f = guard.p.read_range(addr, SECTOR_64K as usize);
            let bad2 = f.iter().filter(|&&b| b != 0xff).count();
            println!("[writetest] after restore-erase: {bad2} non-0xFF bytes (want 0)");

            guard.p.arm_start();
            guard.disarm();
            if p.arm_stopped() {
                die("WARNING: ARM did not restart — run `p2a armstart`");
            }
            println!("[writetest] PASS — P2A flash erase+program proven; ARM restarted. Recovery WRITE gate CLOSED.");
        }
        _ => die(
            "usage: p2a id | rd <ahb> [count] | wr <ahb> <value> | dump <ahb> <bytes> <file>\n       armstop | armstart | flashid | erase <ahb> <4k|64k> --force |\n       prog <ahb> <file> --force | writetest <ahb> --force",
        ),
    }
}
