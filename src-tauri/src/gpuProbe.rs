//! VRAM dan RAM untuk penanda Fits/Tight/Too large (SET-05, Architecture.md bagian 9.1).
//! VRAM dibaca dari DXGI karena `AdapterRAM` di WMI dibatasi 4 GB.

/// VRAM dedicated (byte) dari adapter dengan memori terbesar, atau None jika tidak terbaca (SET-05b).
#[cfg(windows)]
pub fn largestDedicatedVram() -> Option<u64> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut largest = None;
    let mut index = 0;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(index) } {
        index += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        // Microsoft Basic Render Driver adalah adapter perangkat lunak tanpa VRAM sungguhan.
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let vram = desc.DedicatedVideoMemory as u64;
        if vram > 0 && largest.is_none_or(|current| vram > current) {
            largest = Some(vram);
        }
    }
    largest
}

#[cfg(not(windows))]
pub fn largestDedicatedVram() -> Option<u64> {
    None
}

/// RAM fisik yang sedang bebas (byte).
#[cfg(windows)]
pub fn freeRam() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => status.ullAvailPhys,
        Err(_) => 0,
    }
}

#[cfg(not(windows))]
pub fn freeRam() -> u64 {
    0
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn readsMemoryOnThisMachine() {
        // Mesin uji memiliki GPU diskret; mesin tanpa GPU tetap lulus selama hasilnya masuk akal.
        if let Some(vram) = largestDedicatedVram() {
            assert!(vram >= 256 * 1024 * 1024, "{vram}");
        }
        assert!(freeRam() > 0);
    }
}
