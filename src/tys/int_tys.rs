use crate::{
    sym::target::{LINUX_X64, Target},
    tys::layout::TyLayout,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct IntTy {
    pub kind: IntTyKind,
    pub signed: bool,
}
impl IntTy {
    pub fn layout(self, target: Target) -> TyLayout {
        self.kind.layout(target)
    }

    pub fn fits(self, value: i128) -> bool {
        let (min, max) = match self {
            U8 => (u8::MIN.into(), u8::MAX.into()),
            U16 => (u16::MIN.into(), u16::MAX.into()),
            U32 => (u32::MIN.into(), u32::MAX.into()),
            U64 => (u64::MIN.into(), u64::MAX.into()),
            USIZE => (u16::MIN.into(), u16::MAX.into()),
            UPTR => (u16::MIN.into(), u16::MAX.into()),
            I8 => (i8::MIN.into(), i8::MAX.into()),
            I16 => (i16::MIN.into(), i16::MAX.into()),
            I32 => (i32::MIN.into(), i32::MAX.into()),
            I64 => (i64::MIN.into(), i64::MAX.into()),
            ISIZE => (u16::MIN.into(), u16::MAX.into()),
            IPTR => (u16::MIN.into(), u16::MAX.into()),
        };

        (min..=max).contains(&value)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum IntTyKind {
    Normal(NormalIntTy),
    Special(SpecialIntTy),
}
impl IntTyKind {
    pub fn layout(self, target: Target) -> TyLayout {
        match self {
            Self::Normal(ty) => ty.layout(target),
            Self::Special(ty) => ty.layout(target),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum NormalIntTy {
    Byte,
    Short,
    Int,
    Long,
}
impl NormalIntTy {
    pub fn layout(self, target: Target) -> TyLayout {
        assert_eq!(target, LINUX_X64);
        match self {
            Self::Byte => TyLayout::new(1, 1),
            Self::Short => TyLayout::new(2, 2),
            Self::Int => TyLayout::new(4, 4),
            Self::Long => TyLayout::new(8, 8),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SpecialIntTy {
    Size,
    Ptr,
}
impl SpecialIntTy {
    pub fn layout(self, target: Target) -> TyLayout {
        assert_eq!(target, LINUX_X64);
        match self {
            Self::Ptr => TyLayout::new(8, 8),
            Self::Size => TyLayout::new(8, 8),
        }
    }
}

pub const BYTE: IntTyKind = IntTyKind::Normal(NormalIntTy::Byte);
pub const SHORT: IntTyKind = IntTyKind::Normal(NormalIntTy::Short);
pub const INT: IntTyKind = IntTyKind::Normal(NormalIntTy::Int);
pub const LONG: IntTyKind = IntTyKind::Normal(NormalIntTy::Long);
pub const SIZE: IntTyKind = IntTyKind::Special(SpecialIntTy::Size);
pub const PTR: IntTyKind = IntTyKind::Special(SpecialIntTy::Ptr);

pub const U8: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Byte),
    signed: false,
};
pub const U16: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Short),
    signed: false,
};
pub const U32: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Int),
    signed: false,
};
pub const U64: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Long),
    signed: false,
};
pub const USIZE: IntTy = IntTy {
    kind: IntTyKind::Special(SpecialIntTy::Size),
    signed: false,
};
pub const UPTR: IntTy = IntTy {
    kind: IntTyKind::Special(SpecialIntTy::Ptr),
    signed: false,
};
pub const I8: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Byte),
    signed: true,
};
pub const I16: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Short),
    signed: true,
};
pub const I32: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Int),
    signed: true,
};
pub const I64: IntTy = IntTy {
    kind: IntTyKind::Normal(NormalIntTy::Long),
    signed: true,
};
pub const ISIZE: IntTy = IntTy {
    kind: IntTyKind::Special(SpecialIntTy::Size),
    signed: true,
};
pub const IPTR: IntTy = IntTy {
    kind: IntTyKind::Special(SpecialIntTy::Ptr),
    signed: true,
};
