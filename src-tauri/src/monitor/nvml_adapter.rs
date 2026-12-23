use super::sampler::RawGpuReading;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
};

const NVML_SUCCESS: c_int = 0;

#[repr(C)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type NvmlInitFn = unsafe extern "C" fn() -> c_int;
type NvmlShutdownFn = unsafe extern "C" fn() -> c_int;
type NvmlDeviceCountFn = unsafe extern "C" fn(*mut c_uint) -> c_int;
type NvmlDeviceHandleFn = unsafe extern "C" fn(c_uint, *mut *mut c_void) -> c_int;
type NvmlDeviceNameFn = unsafe extern "C" fn(*mut c_void, *mut c_char, c_uint) -> c_int;
type NvmlDeviceUtilFn = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> c_int;
type NvmlDeviceMemFn = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> c_int;

pub struct NvmlAdapter {
    module: HMODULE,
    shutdown: NvmlShutdownFn,
    device_count: NvmlDeviceCountFn,
    device_handle: NvmlDeviceHandleFn,
    device_name: NvmlDeviceNameFn,
    device_util: NvmlDeviceUtilFn,
    device_mem: NvmlDeviceMemFn,
}

// SAFETY: NVML function pointers are process-global and invoked from the single monitor thread.
unsafe impl Send for NvmlAdapter {}

impl NvmlAdapter {
    pub fn try_load() -> Result<Self, ()> {
        let wide: Vec<u16> = "nvml.dll\0".encode_utf16().collect();
        // SAFETY: LOAD_LIBRARY_SEARCH_SYSTEM32 restricts DLL resolution to %SystemRoot%\System32.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err(());
        }

        unsafe fn load<T>(module: HMODULE, name: &[u8]) -> Result<T, ()> {
            let ptr = GetProcAddress(module, name.as_ptr()).ok_or(())?;
            Ok(std::mem::transmute_copy(&ptr))
        }

        // SAFETY: All symbol names are null-terminated C strings matching NVML's C ABI.
        let loaded = unsafe {
            (|| -> Result<Self, ()> {
                let init: NvmlInitFn = load(module, b"nvmlInit_v2\0")?;
                let shutdown: NvmlShutdownFn = load(module, b"nvmlShutdown\0")?;
                let device_count: NvmlDeviceCountFn = load(module, b"nvmlDeviceGetCount_v2\0")?;
                let device_handle: NvmlDeviceHandleFn =
                    load(module, b"nvmlDeviceGetHandleByIndex_v2\0")?;
                let device_name: NvmlDeviceNameFn = load(module, b"nvmlDeviceGetName\0")?;
                let device_util: NvmlDeviceUtilFn =
                    load(module, b"nvmlDeviceGetUtilizationRates\0")?;
                let device_mem: NvmlDeviceMemFn = load(module, b"nvmlDeviceGetMemoryInfo\0")?;
                if init() != NVML_SUCCESS {
                    return Err(());
                }
                Ok(Self {
                    module,
                    shutdown,
                    device_count,
                    device_handle,
                    device_name,
                    device_util,
                    device_mem,
                })
            })()
        };

        if loaded.is_err() {
            // SAFETY: module is a valid handle returned by LoadLibraryExW above.
            unsafe {
                FreeLibrary(module);
            }
        }
        loaded
    }

    pub fn read(&self) -> RawGpuReading {
        let mut count: c_uint = 0;
        // SAFETY: count is a valid mutable stack pointer.
        if unsafe { (self.device_count)(&mut count) } != NVML_SUCCESS {
            return RawGpuReading::TemporarilyUnavailable { name: None };
        }
        if count == 0 {
            return RawGpuReading::UnsupportedHardware;
        }

        let mut handle: *mut c_void = std::ptr::null_mut();
        // SAFETY: handle is a valid stack pointer for device index 0.
        if unsafe { (self.device_handle)(0, &mut handle) } != NVML_SUCCESS || handle.is_null() {
            return RawGpuReading::TemporarilyUnavailable { name: None };
        }

        let mut buf = [0i8; 96];
        // SAFETY: buf is a 96-byte writable buffer for NVML device name.
        let name = if unsafe { (self.device_name)(handle, buf.as_mut_ptr(), buf.len() as c_uint) }
            == NVML_SUCCESS
        {
            // SAFETY: NVML null-terminates the buffer on NVML_SUCCESS.
            unsafe { CStr::from_ptr(buf.as_ptr()) }
                .to_str()
                .ok()
                .map(str::to_owned)
        } else {
            None
        };

        let mut util = NvmlUtilization { gpu: 0, memory: 0 };
        let mut mem = NvmlMemory {
            total: 0,
            free: 0,
            used: 0,
        };
        // SAFETY: util and mem are valid stack structs matching NVML C ABI.
        let ok = unsafe {
            (self.device_util)(handle, &mut util) == NVML_SUCCESS
                && (self.device_mem)(handle, &mut mem) == NVML_SUCCESS
        };
        if !ok {
            return RawGpuReading::TemporarilyUnavailable { name };
        }

        RawGpuReading::Available {
            name: name.unwrap_or_else(|| "NVIDIA GPU".into()),
            utilization_percent: util.gpu,
            vram_used_bytes: mem.used,
            vram_total_bytes: mem.total,
        }
    }
}

impl Drop for NvmlAdapter {
    fn drop(&mut self) {
        // SAFETY: Paired with successful nvmlInit_v2 and LoadLibraryExW.
        unsafe {
            let _ = (self.shutdown)();
            FreeLibrary(self.module);
        }
    }
}
