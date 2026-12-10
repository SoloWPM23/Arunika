//! Pembaca VRAM dan RAM bebas untuk penanda kecocokan model.
/// Mengembalikan VRAM dedicated terbesar dari adapter non-software.
#[cfg(windows)]
pub fn largestDedicatedVram() -> Option<u64> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut largest = None;
    let mut index = 0;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(index) } {
        index += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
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

/// Tanpa Windows, VRAM tidak diketahui.
#[cfg(not(windows))]
pub fn largestDedicatedVram() -> Option<u64> {
    None
}

/// Mengembalikan RAM fisik yang sedang bebas.
#[cfg(windows)]
pub fn freeRam() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => status.ullAvailPhys,
        Err(_) => 0,
    }
}

/// Tanpa Windows, RAM bebas dianggap nol.
#[cfg(not(windows))]
pub fn freeRam() -> u64 {
    0
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Memori komputer ini terbaca dengan nilai masuk akal.
    #[test]
    fn readsMemoryOnThisMachine() {
        if let Some(vram) = largestDedicatedVram() {
            assert!(vram >= 256 * 1024 * 1024, "{vram}");
        }
        assert!(freeRam() > 0);
    }
}
