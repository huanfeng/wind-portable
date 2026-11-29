//! 系统目录部署的文件计划（纯逻辑，非 Windows 宿主上也能跑测试）。
//!
//! 与 `registration` 的分工：这里只算「复制哪些文件到哪里、对哪份副本注册」，
//! 实际复制与 regsvr32 在 `registration`。

use std::path::{Path, PathBuf};

use crate::layout::PortableConfig;
use crate::variant::Variant;

/// 系统目录里 `name` 的落点：`<sysroot>\System32|SysWOW64\IME\<app_name>\<name>`。
pub fn system_file_path(sysroot: &Path, variant: &Variant, name: &str, x86: bool) -> PathBuf {
    sysroot
        .join(if x86 { "SysWOW64" } else { "System32" })
        .join("IME")
        .join(variant.app_name)
        .join(name)
}

/// 系统目录部署要做的文件操作（纯数据，便于测试）。
#[derive(Debug, PartialEq)]
pub struct SystemDeployPlan {
    /// 64 位侧的 `(源, 系统副本)`。ARM64 包里转发器按自身目录找实现，所以实现 DLL 排在前、
    /// 注册入口（`cfg.tsf_dll`）排最后——转发器落地时实现已就位。
    pub copies: Vec<(PathBuf, PathBuf)>,
    /// 对哪份系统副本跑 System32 的 regsvr32（即 `cfg.tsf_dll` 的副本）。
    pub register: PathBuf,
    /// x86 实现的 `(源, 系统副本)`，由 SysWOW64 的 regsvr32 注册。
    pub x86: Option<(PathBuf, PathBuf)>,
}

pub fn plan_system_deploy(
    sysroot: &Path,
    cfg: &PortableConfig,
    variant: &Variant,
) -> Option<SystemDeployPlan> {
    let dll = cfg.tsf_dll.as_deref()?;
    let to_sys = |src: &Path, x86: bool| {
        let name = src.file_name().unwrap_or_default().to_string_lossy();
        system_file_path(sysroot, variant, &name, x86)
    };
    let mut copies: Vec<(PathBuf, PathBuf)> = cfg
        .tsf_impl_dlls()
        .into_iter()
        .map(|p| (p.to_path_buf(), to_sys(p, false)))
        .collect();
    let register = system_file_path(sysroot, variant, &variant.dll_name, false);
    copies.push((dll.to_path_buf(), register.clone()));
    let x86 = cfg
        .tsf_dll_x86
        .as_deref()
        .map(|p| (p.to_path_buf(), to_sys(p, true)));
    Some(SystemDeployPlan {
        copies,
        register,
        x86,
    })
}

/// 注销时要从 64 位系统目录清掉的实现 DLL（转发器本体另算）。
pub fn system_impl_copies(sysroot: &Path, variant: &Variant) -> Vec<PathBuf> {
    [&variant.dll_name_arm64, &variant.dll_name_x64]
        .into_iter()
        .map(|n| system_file_path(sysroot, variant, n, false))
        .collect()
}

#[cfg(test)]
#[path = "deploy_plan_tests.rs"]
mod tests;
