use super::*;
use std::path::PathBuf;

fn cfg(dir: &str, dev: bool, arm: bool, x86: bool) -> (PortableConfig, Variant) {
    let v = Variant::new(dev);
    let d = PathBuf::from(dir);
    let sfx = if dev { "_dev" } else { "" };
    let c = PortableConfig {
        root_dir: d.clone(),
        userdata_dir: d.join("userdata"),
        portable_marker: d.join("portable_mode"),
        service_exe: d.join("wind_input.exe"),
        setting_exe: d.join("wind_setting.exe"),
        tsf_dll: Some(d.join(format!("wind_tsf{sfx}.dll"))),
        tsf_dll_arm64: arm.then(|| d.join(format!("wind_tsf_arm64{sfx}.dll"))),
        tsf_dll_x64: arm.then(|| d.join(format!("wind_tsf_x64{sfx}.dll"))),
        tsf_dll_x86: x86.then(|| d.join(format!("wind_tsf_x86{sfx}.dll"))),
        system_deploy: true,
        icon_path: None,
    };
    (c, v)
}

fn sys(p: &str) -> PathBuf {
    PathBuf::from(p)
}

/// x64 包：只复制 wind_tsf.dll(+x86)，不多出实现 DLL——x64 行为不变。
#[test]
fn x64_pack_plan_is_unchanged() {
    let (c, v) = cfg("/p", false, false, true);
    let plan = plan_system_deploy(Path::new("/w"), &c, &v).unwrap();
    assert_eq!(
        plan.copies,
        vec![(
            sys("/p/wind_tsf.dll"),
            sys("/w/System32/IME/WindInput/wind_tsf.dll")
        )]
    );
    assert_eq!(plan.register, sys("/w/System32/IME/WindInput/wind_tsf.dll"));
    assert_eq!(
        plan.x86,
        Some((
            sys("/p/wind_tsf_x86.dll"),
            sys("/w/SysWOW64/IME/WindInput/wind_tsf_x86.dll")
        ))
    );
}

/// ARM64 包：两份实现随转发器进 System32\IME，实现在前、转发器最后；注册的是转发器，
/// x86 实现仍进 SysWOW64。
#[test]
fn arm64_pack_copies_impls_before_forwarder() {
    let (c, v) = cfg("/p", false, true, true);
    let plan = plan_system_deploy(Path::new("/w"), &c, &v).unwrap();
    let dsts: Vec<_> = plan.copies.iter().map(|(_, d)| d.clone()).collect();
    let dir = "/w/System32/IME/WindInput";
    assert_eq!(
        dsts,
        vec![
            sys(&format!("{dir}/wind_tsf_arm64.dll")),
            sys(&format!("{dir}/wind_tsf_x64.dll")),
            sys(&format!("{dir}/wind_tsf.dll")),
        ]
    );
    assert_eq!(plan.register, sys(&format!("{dir}/wind_tsf.dll")));
    assert_eq!(plan.copies.last().unwrap().1, plan.register);
    assert_eq!(
        plan.x86.unwrap().1,
        sys("/w/SysWOW64/IME/WindInput/wind_tsf_x86.dll")
    );
}

/// dev 变体用 `WindInputDev` 目录与 `_dev` 文件名，不与 release 副本撞车。
#[test]
fn dev_variant_uses_dev_dir_and_names() {
    let (c, v) = cfg("/p", true, true, false);
    let plan = plan_system_deploy(Path::new("/w"), &c, &v).unwrap();
    assert!(plan
        .copies
        .iter()
        .all(|(_, d)| d.starts_with("/w/System32/IME/WindInputDev")));
    assert_eq!(
        plan.register,
        sys("/w/System32/IME/WindInputDev/wind_tsf_dev.dll")
    );
    assert!(plan.x86.is_none());
}

#[test]
fn no_tsf_dll_means_no_plan() {
    let (mut c, v) = cfg("/p", false, true, true);
    c.tsf_dll = None;
    assert!(plan_system_deploy(Path::new("/w"), &c, &v).is_none());
}

/// 注销清理的实现 DLL 清单只含 arm64/x64 两个名字，不含转发器与 x86。
#[test]
fn impl_copies_to_remove_exclude_forwarder_and_x86() {
    let v = Variant::new(false);
    let got = system_impl_copies(Path::new("/w"), &v);
    assert_eq!(
        got,
        vec![
            sys("/w/System32/IME/WindInput/wind_tsf_arm64.dll"),
            sys("/w/System32/IME/WindInput/wind_tsf_x64.dll"),
        ]
    );
}
