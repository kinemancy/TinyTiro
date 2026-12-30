//! Startup CPU feature detection and thread-count check for tinyasr on Windows x64.

#[derive(Debug, Clone, Copy)]
pub struct CpuReport {
    pub logical_cpus: usize,
    pub has_avx2: bool,
    pub has_sse42: bool,
}

pub fn check_cpu() -> CpuReport {
    let logical_cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let (has_avx2, has_sse42) = (
        std::is_x86_feature_detected!("avx2"),
        std::is_x86_feature_detected!("sse4.2"),
    );

    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let (has_avx2, has_sse42) = (false, false);

    CpuReport {
        logical_cpus,
        has_avx2,
        has_sse42,
    }
}
