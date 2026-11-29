//! 便携布局探测（对应 C# `PortableConfig`）。
//!
//! 在 launcher 所在目录及其上级、当前工作目录及其上级中，寻找服务程序，定位整套便携布局：
//! 服务/设置 exe、TSF DLL（x64/x86）、userdata 目录、便携标记、图标。

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::variant::{self, Variant};

/// 启动器要在 `userdata/` 下预建的子目录（`userdata` 本身另建）。
///
/// **只放用户数据**。`cache` / `logs` 是本机状态，便携形态下在同级的 `localdata/`
/// （见 wind-config 的 `portable_localdata_dir`，论坛 t120），由服务端按需自建；
/// 这里再建就会在 `userdata/` 下留两个永远为空的壳（论坛 t252）。
pub const USERDATA_SUBDIRS: &[&str] = &["themes"];

/// 探测到的便携布局。
#[derive(Debug, Clone)]
pub struct PortableConfig {
    /// 便携包根目录（服务 exe 所在的逻辑根）。
    pub root_dir: PathBuf,
    /// 便携数据目录（root/userdata）。
    pub userdata_dir: PathBuf,
    /// 便携标记文件路径（root/portable_mode）。写入一律用新名；读取侧另认旧名，
    /// 见 [`crate::variant::has_portable_marker_in`]。
    pub portable_marker: PathBuf,
    /// 服务可执行文件绝对路径。
    pub service_exe: PathBuf,
    /// 设置程序绝对路径（可能尚不存在，取约定位置）。
    pub setting_exe: PathBuf,
    /// 注册用的 TSF 64 位 DLL 路径（不存在则 None）。x64 包是 x64 实现本体；
    /// ARM64 包是 ARM64X 转发器，实现在同目录的 `tsf_dll_arm64` / `tsf_dll_x64`。
    pub tsf_dll: Option<PathBuf>,
    /// ARM64 包的 ARM64 实现（`wind_tsf_arm64.dll`，与转发器同目录；x64/x86 包恒为 None）。
    pub tsf_dll_arm64: Option<PathBuf>,
    /// ARM64 包的 x64 实现（`wind_tsf_x64.dll`，与转发器同目录；x64/x86 包恒为 None）。
    pub tsf_dll_x64: Option<PathBuf>,
    /// TSF x86 DLL 路径（不存在则 None）。
    pub tsf_dll_x86: Option<PathBuf>,
    /// 是否把 TSF DLL 部署进系统目录（`system_deploy` 标记存在即开启，**默认关**）。
    /// 见 [`crate::variant::SYSTEM_DEPLOY_MARKER_NAME`]。
    pub system_deploy: bool,
    /// 托盘/窗口图标路径（不存在则 None）。第二阶段接入真实 .ico 图标时使用；
    /// 当前托盘用纯色图标。
    #[allow(dead_code)]
    pub icon_path: Option<PathBuf>,
}

impl PortableConfig {
    /// 转发器需要的实现 DLL（存在的那些）。非空即 ARM64 包形态。
    pub fn tsf_impl_dlls(&self) -> Vec<&Path> {
        [&self.tsf_dll_arm64, &self.tsf_dll_x64]
            .into_iter()
            .filter_map(|p| p.as_deref())
            .collect()
    }
}

/// 用当前进程位置 + 工作目录探测便携布局。
///
/// **不因"位于系统保护目录"而失败**：那里的文件同样是齐全的一套便携包，探测不该谎称
/// 找不到。保护目录改由 [`crate::registration::installed_conflict`] 报为冲突——便携模式
/// 禁用、但"把这套文件复制到别处"的逃生口保持可用（探测失败会连 `ServiceManager` 一起
/// 丢掉，复制部署便无源可用）。探测失败只保留一种含义：**真的没找到服务 exe**。
pub fn detect(variant: &Variant) -> Result<PortableConfig> {
    let exe = std::env::current_exe().ok();
    let exe_dir = exe.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    let wd = std::env::current_dir().ok();
    let candidates = candidate_roots(exe_dir.as_deref(), wd.as_deref());
    detect_from(variant, &candidates)
}

/// 纯逻辑：在给定候选根目录中按序探测，命中第一个含服务 exe 的根。
pub fn detect_from(variant: &Variant, candidates: &[PathBuf]) -> Result<PortableConfig> {
    for root in candidates {
        let Some(svc) = first_existing(&build_candidates(root, &variant.service_name)) else {
            continue;
        };
        let setting = first_existing(&build_candidates(root, &variant.setting_name))
            .unwrap_or_else(|| root.join(&variant.setting_name));
        let tsf_dll = first_existing(&build_candidates(root, &variant.dll_name));
        let tsf_dll_x86 = first_existing(&build_candidates(root, &variant.dll_name_x86));
        // 实现 DLL 只认转发器所在目录：转发器按自身目录找它们，别处的同名文件没有意义。
        let sibling = |name: &str| {
            tsf_dll
                .as_deref()
                .and_then(Path::parent)
                .map(|d| d.join(name))
                .filter(|p| p.is_file())
        };
        let tsf_dll_arm64 = sibling(&variant.dll_name_arm64);
        let tsf_dll_x64 = sibling(&variant.dll_name_x64);
        let icon_path = first_existing(&[
            root.join("wind_portable")
                .join("res")
                .join("wind_input_portable.ico"),
            root.join("res").join("wind_input_portable.ico"),
            root.join("wind_tsf").join("res").join("wind_input.ico"),
        ]);
        let userdata_dir = variant::portable_data_dir(root);
        return Ok(PortableConfig {
            root_dir: root.clone(),
            userdata_dir,
            portable_marker: root.join(variant::PORTABLE_MARKER_NAME),
            service_exe: svc,
            setting_exe: setting,
            tsf_dll,
            tsf_dll_x86,
            tsf_dll_arm64,
            tsf_dll_x64,
            system_deploy: variant::has_system_deploy_marker_in(root),
            icon_path,
        });
    }
    bail!(
        "未找到 {}，请先构建主服务或将 launcher 放到打包目录中",
        variant.service_name
    );
}

/// 部署源目录探测：找到第一个含服务 exe 的候选根（用于"复制部署"功能）。
/// 第二阶段（zip/目录部署）接入；当前未使用。
#[allow(dead_code)]
pub fn find_deploy_source_dir(variant: &Variant) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    let exe_dir = exe.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    let wd = std::env::current_dir().ok();
    let candidates = candidate_roots(exe_dir.as_deref(), wd.as_deref());
    candidates
        .into_iter()
        .find(|root| first_existing(&build_candidates(root, &variant.service_name)).is_some())
}

/// 候选根目录：exe 目录、其上级、cwd、其上级（去重、规整为绝对路径）。
fn candidate_roots(exe_dir: Option<&Path>, wd: Option<&Path>) -> Vec<PathBuf> {
    let mut raw: Vec<PathBuf> = Vec::new();
    let mut push = |p: Option<&Path>| {
        if let Some(p) = p {
            raw.push(p.to_path_buf());
            if let Some(parent) = p.parent() {
                raw.push(parent.to_path_buf());
            }
        }
    };
    push(exe_dir);
    push(wd);
    unique_paths(&raw)
}

/// 在 root、root/build、root/build_dev 三处找文件名 `name`。
fn build_candidates(root: &Path, name: &str) -> Vec<PathBuf> {
    vec![
        root.join(name),
        root.join("build").join(name),
        root.join("build_dev").join(name),
    ]
}

/// 返回首个存在的文件路径。
fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.is_file()).cloned()
}

/// 去重（按路径串大小写不敏感比较），保持顺序。
///
/// 不做 `fs::canonicalize`：Windows 上它会返回 `\\?\` verbatim 前缀，破坏后续保护目录
/// 前缀匹配与注册表 DLL 路径比较（C# 用的是不带前缀的 `Path.GetFullPath`）。候选目录均来自
/// `current_exe`/`current_dir` 及其 `parent`，本就是干净的绝对路径。
fn unique_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<PathBuf> = Vec::new();
    for p in paths {
        let key = p.to_string_lossy().to_lowercase();
        if !seen.contains(&key) {
            seen.push(key);
            out.push(p.clone());
        }
    }
    out
}

/// 是否位于系统保护目录（Program Files / Windows 等）。
pub fn is_protected_dir(dir: &Path) -> bool {
    let prefixes: Vec<String> = [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "SystemRoot",
    ]
    .iter()
    .filter_map(|k| std::env::var(k).ok())
    .filter(|v| !v.is_empty())
    .collect();
    is_protected_under(dir, &prefixes)
}

/// 纯逻辑：`dir` 是否在任一前缀目录之下。
///
/// 不做 `fs::canonicalize`（同 `unique_paths` 的理由，避免 Windows `\\?\` 前缀）；`dir`
/// 来自 `current_exe` 的 parent，已是绝对路径。
fn is_protected_under(dir: &Path, prefixes: &[String]) -> bool {
    let lower = dir.to_string_lossy().to_lowercase();
    prefixes.iter().any(|p| {
        let pfx = p.to_lowercase();
        let pfx = pfx.trim_end_matches(['\\', '/']);
        lower.starts_with(&format!("{pfx}\\")) || lower.starts_with(&format!("{pfx}/"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tempdir() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let d =
            std::env::temp_dir().join(format!("wind_portable_layout_{}_{}", std::process::id(), n));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// 守门：`userdata/` 下不得预建本机状态目录（论坛 t252）。
    #[test]
    fn userdata_subdirs_exclude_local_state() {
        for bad in ["cache", "logs"] {
            assert!(!USERDATA_SUBDIRS.contains(&bad), "{bad} 属于 localdata");
        }
    }

    #[test]
    fn detect_finds_service_in_root() {
        let v = Variant::new(false);
        let root = tempdir();
        std::fs::write(root.join("wind_input.exe"), b"x").unwrap();
        std::fs::write(root.join("wind_tsf.dll"), b"x").unwrap();
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert_eq!(cfg.service_exe, root.join("wind_input.exe"));
        assert_eq!(cfg.tsf_dll, Some(root.join("wind_tsf.dll")));
        assert_eq!(cfg.tsf_dll_x86, None);
        assert_eq!(cfg.userdata_dir, root.join("userdata"));
        assert_eq!(cfg.portable_marker, root.join("portable_mode"));
        // setting 不存在 → 取约定位置。
        assert_eq!(cfg.setting_exe, root.join("wind_setting.exe"));
    }

    /// 守门：系统目录部署**默认关**，只由 `system_deploy` 标记开启。
    ///
    /// 默认值本身就是这个特性的要点——`System32\IME\` 与 `InstallDir` 是与安装版共用的
    /// 落点，默认开会让同机共存的两者互相覆盖。翻转默认值必须先改到这条断言。
    #[test]
    fn system_deploy_defaults_off_and_opts_in_by_marker() {
        let v = Variant::new(false);
        let root = tempdir();
        std::fs::write(root.join("wind_input.exe"), b"x").unwrap();
        std::fs::write(root.join("wind_tsf.dll"), b"x").unwrap();

        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert!(!cfg.system_deploy, "无标记时必须默认就地部署");

        std::fs::write(root.join(variant::SYSTEM_DEPLOY_MARKER_NAME), b"").unwrap();
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert!(
            cfg.system_deploy,
            "有 system_deploy 标记时应开启系统目录部署"
        );
    }

    /// ARM64 包：转发器同目录的 arm64/x64 实现各占一个槽位，dev 变体认 `_dev` 名。
    #[test]
    fn detect_finds_arm64_impl_slots_next_to_forwarder() {
        for (is_dev, sfx) in [(false, ""), (true, "_dev")] {
            let v = Variant::new(is_dev);
            let root = tempdir();
            std::fs::write(root.join(format!("wind_input{sfx}.exe")), b"x").unwrap();
            for n in [
                format!("wind_tsf{sfx}.dll"),
                format!("wind_tsf_arm64{sfx}.dll"),
                format!("wind_tsf_x64{sfx}.dll"),
            ] {
                std::fs::write(root.join(n), b"x").unwrap();
            }
            let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
            assert_eq!(cfg.tsf_dll, Some(root.join(format!("wind_tsf{sfx}.dll"))));
            assert_eq!(
                cfg.tsf_dll_arm64,
                Some(root.join(format!("wind_tsf_arm64{sfx}.dll")))
            );
            assert_eq!(
                cfg.tsf_dll_x64,
                Some(root.join(format!("wind_tsf_x64{sfx}.dll")))
            );
            assert_eq!(cfg.tsf_impl_dlls().len(), 2);
        }
    }

    /// x64 包没有实现槽位：行为与引入 ARM64 前一致；dev 包不认 release 名的实现。
    #[test]
    fn x64_pack_has_no_impl_slots() {
        let v = Variant::new(false);
        let root = tempdir();
        std::fs::write(root.join("wind_input.exe"), b"x").unwrap();
        std::fs::write(root.join("wind_tsf.dll"), b"x").unwrap();
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert!(cfg.tsf_dll_arm64.is_none() && cfg.tsf_dll_x64.is_none());
        assert!(cfg.tsf_impl_dlls().is_empty());

        // dev 实现名在 release 变体下不算槽位
        std::fs::write(root.join("wind_tsf_arm64_dev.dll"), b"x").unwrap();
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert!(cfg.tsf_dll_arm64.is_none());
    }

    /// 实现 DLL 不在转发器目录（散落在别的候选目录）时不认。
    #[test]
    fn impl_in_other_dir_is_ignored() {
        let v = Variant::new(false);
        let root = tempdir();
        std::fs::write(root.join("wind_input.exe"), b"x").unwrap();
        std::fs::create_dir_all(root.join("build")).unwrap();
        std::fs::write(root.join("build").join("wind_tsf.dll"), b"x").unwrap();
        std::fs::write(root.join("wind_tsf_arm64.dll"), b"x").unwrap();
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert_eq!(cfg.tsf_dll, Some(root.join("build").join("wind_tsf.dll")));
        assert!(cfg.tsf_dll_arm64.is_none());
    }

    #[test]
    fn detect_finds_service_in_build_subdir() {
        let v = Variant::new(false);
        let root = tempdir();
        std::fs::create_dir_all(root.join("build_dev")).unwrap();
        std::fs::write(root.join("build_dev").join("wind_input.exe"), b"x").unwrap();
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert_eq!(
            cfg.service_exe,
            root.join("build_dev").join("wind_input.exe")
        );
        assert_eq!(cfg.root_dir, root);
    }

    /// 位于系统保护目录**不**让探测失败。
    ///
    /// 回归：保护目录曾在 `detect` 开头直接 `bail!`，导致安装版（默认装在 Program Files）
    /// 里连 `PortableConfig` 都构造不出来 → `ServiceManager` 为 None → 「复制部署」按钮
    /// 被 `desired_enables` 的 detect_error 分支全灰，用户无法把安装版复制出去当便携用。
    /// 保护目录现由 `registration::installed_conflict` 报为冲突（便携功能禁用、部署放行）。
    #[test]
    fn detect_succeeds_inside_protected_dir() {
        let v = Variant::new(false);
        let root = tempdir();
        std::fs::write(root.join("wind_input.exe"), b"x").unwrap();
        // 把 root 自身当作"保护目录前缀"，确认判定确实命中……
        let prefixes = vec![root.to_string_lossy().to_string()];
        assert!(is_protected_under(&root.join("sub"), &prefixes));
        // ……而探测层照常给出完整布局，不因此失败。
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert_eq!(cfg.root_dir, root);
    }

    #[test]
    fn detect_errors_when_no_service() {
        let v = Variant::new(false);
        let root = tempdir();
        let err = detect_from(&v, &[root]).unwrap_err();
        assert!(err.to_string().contains("wind_input.exe"));
    }

    #[test]
    fn dev_variant_finds_dev_service() {
        let v = Variant::new(true);
        let root = tempdir();
        std::fs::write(root.join("wind_input_dev.exe"), b"x").unwrap();
        let cfg = detect_from(&v, std::slice::from_ref(&root)).unwrap();
        assert_eq!(cfg.service_exe, root.join("wind_input_dev.exe"));
    }

    #[test]
    fn protected_under_matches_prefix() {
        let prefixes = vec![r"C:\Program Files".to_string()];
        // 直接构造路径串比较逻辑（不依赖真实文件系统）。
        assert!(is_protected_under(
            Path::new(r"C:\Program Files\Wind"),
            &prefixes
        ));
        assert!(!is_protected_under(Path::new(r"D:\Apps\Wind"), &prefixes));
        // 前缀的兄弟目录不应误判。
        assert!(!is_protected_under(
            Path::new(r"C:\Program FilesX\Wind"),
            &prefixes
        ));
    }
}
