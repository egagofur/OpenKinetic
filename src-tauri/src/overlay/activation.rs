//! Pure activation-policy decision (Requirement 1.1, 3.2, 3.3): separates "which OS, did the tray come up"
//! from the real AppKit call, so the decision is testable without a GUI.

/// The platform OpenKinetic is running on, as far as activation policy cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    MacOs,
    Other,
}

/// The activation policy to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationPolicyChoice {
    Accessory,
    Regular,
}

/// Pure decision: Accessory only on macOS, and only when the tray came up (Requirement 1.1, 3.2, 3.3).
pub fn desired_policy(os: TargetOs, tray_ready: bool) -> ActivationPolicyChoice {
    match (os, tray_ready) {
        (TargetOs::MacOs, true) => ActivationPolicyChoice::Accessory,
        _ => ActivationPolicyChoice::Regular,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessory_only_on_macos_with_tray_ready() {
        assert_eq!(desired_policy(TargetOs::MacOs, true), ActivationPolicyChoice::Accessory, "1.1, 3.3");
        assert_eq!(desired_policy(TargetOs::MacOs, false), ActivationPolicyChoice::Regular, "3.3: tray fallback");
        assert_eq!(desired_policy(TargetOs::Other, true), ActivationPolicyChoice::Regular, "3.2: non-macOS stays regular");
        assert_eq!(desired_policy(TargetOs::Other, false), ActivationPolicyChoice::Regular, "3.2");
    }
}
