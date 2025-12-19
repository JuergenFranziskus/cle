pub const LINUX_X86_64: Target = Target::Machine(Arch::X86_64, Os::Linux);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Machine(Arch, Os),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
}
