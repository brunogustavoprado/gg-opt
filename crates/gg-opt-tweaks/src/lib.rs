pub mod m1_debloat;
pub mod m2_kernel_ram;
pub mod m3_gpu_display;
pub mod m4_network;
pub mod m5_input_usb;
pub mod m6_storage_boot;
pub mod m7_system_safety;
pub mod m8_regedit_kernel_ui;
pub mod m9_regedit_net_storage;
pub mod m10_linux_lean;

use gg_opt_core::{ProfileTier, Tweak, TweakCategory};

pub fn all_tweaks() -> Vec<Box<dyn Tweak>> {
    let mut all = Vec::with_capacity(110);
    all.extend(m1_debloat::tweaks());
    all.extend(m2_kernel_ram::tweaks());
    all.extend(m3_gpu_display::tweaks());
    all.extend(m4_network::tweaks());
    all.extend(m5_input_usb::tweaks());
    all.extend(m6_storage_boot::tweaks());
    all.extend(m7_system_safety::tweaks());
    all.extend(m8_regedit_kernel_ui::tweaks());
    all.extend(m9_regedit_net_storage::tweaks());
    all.extend(m10_linux_lean::tweaks());
    all.sort_by_key(|t| t.meta().number);
    all
}

pub fn tweaks_for_profile(profile: ProfileTier) -> Vec<Box<dyn Tweak>> {
    all_tweaks()
        .into_iter()
        .filter(|t| t.meta().profiles.contains(&profile))
        .collect()
}

pub fn tweaks_for_category(cat: TweakCategory) -> Vec<Box<dyn Tweak>> {
    all_tweaks()
        .into_iter()
        .filter(|t| t.meta().category == cat)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_integrity() {
        let tweaks = all_tweaks();
        assert!(
            tweaks.len() >= 100,
            "Expected at least 100 tweaks, found {}",
            tweaks.len()
        );
        let mut ids = HashSet::new();
        let mut nums = HashSet::new();
        let mut cats = HashSet::new();
        for t in &tweaks {
            let m = t.meta();
            assert!(ids.insert(m.id), "Duplicate tweak id: {}", m.id);
            assert!(nums.insert(m.number), "Duplicate tweak number: {}", m.number);
            cats.insert(m.category);
        }
        assert_eq!(cats.len(), 10, "All 10 categories must be populated");
    }
}
