use super::*;

// Positive and negative tests
#[test]
fn maps_architecture_codes() {
    assert_eq!(arch_from_code(9), Arch::X64);
    assert_eq!(arch_from_code(12), Arch::Arm64);
    assert_eq!(arch_from_code(0), Arch::Other);
}
