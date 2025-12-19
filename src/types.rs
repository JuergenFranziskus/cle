use crate::{
    symbols::Symbols,
    target::{LINUX_X86_64, Target},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Never,
    Unit,
    Int(IntTy),
    Func(FuncTy),
    Ptr(PtrTy),
}
impl Ty {
    pub fn layout(&self, sym: &Symbols) -> Layout {
        match self {
            Self::Never => Layout::new(0, 1),
            Self::Unit => Layout::new(0, 1),
            Self::Int(t) => t.layout(sym.target()),
            Self::Func(f) => f.layout(sym),
            Self::Ptr(p) => p.layout(sym),
        }
    }
    pub fn is_sized(&self, sym: &Symbols) -> bool {
        self.layout(sym).size.is_some()
    }
}
impl From<IntTy> for Ty {
    fn from(value: IntTy) -> Self {
        Self::Int(value)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Layout {
    pub size: Option<Size>,
    pub align: Align,
}
impl Layout {
    pub fn new(size: i64, align: i64) -> Self {
        Self {
            size: Some(Size::new(size)),
            align: Align::new(align),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Size(i64);
impl Size {
    pub fn new(bytes: i64) -> Self {
        assert!(bytes >= 0);
        Self(bytes)
    }
    pub fn bytes(self) -> i64 {
        self.0
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Align(i64);
impl Align {
    pub fn new(bytes: i64) -> Self {
        assert!(bytes >= 0);
        assert!(bytes.count_ones() == 1);
        Self(bytes)
    }
    pub fn bytes(self) -> i64 {
        self.0
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct IntTy {
    pub kind: IntKind,
    pub signed: bool,
}
impl IntTy {
    pub fn with_kind(mut self, kind: IntKind) -> Self {
        self.kind = kind;
        self
    }
    pub fn with_signed(mut self, signed: bool) -> Self {
        self.signed = signed;
        self
    }
}
impl IntTy {
    pub fn layout(self, target: Target) -> Layout {
        self.kind.layout(target)
    }

    pub fn fits(self, value: i128) -> bool {
        let (min, max) = match (self.kind, self.signed) {
            (IntKind::Byte, false) => (0, u8::MAX as i128),
            (IntKind::TwoByte, false) => (0, u16::MAX as i128),
            (IntKind::FourByte, false) => (0, u32::MAX as i128),
            (IntKind::EightByte, false) => (0, u64::MAX as i128),
            (IntKind::Size, false) => (0, u16::MAX as i128),
            (IntKind::Pointer, false) => (0, u16::MAX as i128),

            (IntKind::Byte, true) => (i8::MIN as i128, i8::MAX as i128),
            (IntKind::TwoByte, true) => (i16::MIN as i128, i16::MAX as i128),
            (IntKind::FourByte, true) => (i32::MIN as i128, i32::MAX as i128),
            (IntKind::EightByte, true) => (i64::MIN as i128, i64::MAX as i128),
            (IntKind::Size, true) => (i16::MIN as i128, i16::MAX as i128),
            (IntKind::Pointer, true) => (i16::MIN as i128, i16::MAX as i128),
        };

        min <= value && value <= max
    }

    pub fn rank(self) -> u8 {
        self.kind.rank()
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IntKind {
    Byte,
    TwoByte,
    FourByte,
    EightByte,
    Size,
    Pointer,
}
impl IntKind {
    pub fn unsigned(self) -> IntTy {
        IntTy {
            kind: self,
            signed: false,
        }
    }
    pub fn signed(self) -> IntTy {
        IntTy {
            kind: self,
            signed: true,
        }
    }

    pub fn layout(self, target: Target) -> Layout {
        match (target, self) {
            (LINUX_X86_64, Self::Byte) => Layout::new(1, 1),
            (LINUX_X86_64, Self::TwoByte) => Layout::new(2, 2),
            (LINUX_X86_64, Self::FourByte) => Layout::new(4, 4),
            (LINUX_X86_64, Self::EightByte) => Layout::new(8, 8),
            (LINUX_X86_64, Self::Size) => Layout::new(8, 8),
            (LINUX_X86_64, Self::Pointer) => Layout::new(8, 8),
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Byte => 1,
            Self::TwoByte => 2,
            Self::Size => 2,
            Self::Pointer => 2,
            Self::FourByte => 3,
            Self::EightByte => 4,
        }
    }
}

pub const I8: IntTy = IntTy {
    kind: IntKind::Byte,
    signed: true,
};
pub const I16: IntTy = IntTy {
    kind: IntKind::TwoByte,
    signed: true,
};
pub const I32: IntTy = IntTy {
    kind: IntKind::FourByte,
    signed: true,
};
pub const I64: IntTy = IntTy {
    kind: IntKind::EightByte,
    signed: true,
};
pub const ISIZE: IntTy = IntTy {
    kind: IntKind::Size,
    signed: true,
};
pub const IPTR: IntTy = IntTy {
    kind: IntKind::Pointer,
    signed: true,
};
pub const U8: IntTy = IntTy {
    kind: IntKind::Byte,
    signed: false,
};
pub const U16: IntTy = IntTy {
    kind: IntKind::TwoByte,
    signed: false,
};
pub const U32: IntTy = IntTy {
    kind: IntKind::FourByte,
    signed: false,
};
pub const U64: IntTy = IntTy {
    kind: IntKind::EightByte,
    signed: false,
};
pub const USIZE: IntTy = IntTy {
    kind: IntKind::Size,
    signed: false,
};
pub const UPTR: IntTy = IntTy {
    kind: IntKind::Pointer,
    signed: false,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncTy {
    pub ret_ty: Box<Ty>,
    pub param_tys: Vec<Ty>,
}
impl FuncTy {
    pub fn layout(&self, sym: &Symbols) -> Layout {
        assert_eq!(sym.target(), LINUX_X86_64);

        Layout::new(8, 8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtrTy {
    pub pointee: Box<Ty>,
    pub mutable: bool,
}
impl PtrTy {
    fn layout(&self, sym: &Symbols) -> Layout {
        assert_eq!(sym.target(), LINUX_X86_64);

        Layout::new(8, 8)
    }
}
