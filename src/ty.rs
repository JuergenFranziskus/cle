use std::rc::Rc;

use crate::{
    sym::{Sym, target::Target},
    ty::layout::TyLayout,
};

pub mod layout;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Error,
    Never,
    Unit,
    Bool,
    Int(IntTy),
    Fun(Rc<FunTy>),
    Ptr(Rc<PtrTy>),
    Array(Rc<ArrayTy>),
}
impl Ty {
    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error)
    }
    pub fn is_never(&self) -> bool {
        matches!(self, Self::Never)
    }

    pub fn layout(&self, sym: &Sym) -> TyLayout {
        match self {
            Self::Error => TyLayout::new(0, 1),
            Self::Never => TyLayout::new(0, 1),
            Self::Unit => TyLayout::new(0, 1),
            Self::Bool => TyLayout::new(1, 1),
            Self::Int(ty) => ty.layout(sym),
            Self::Fun(fun_ty) => fun_ty.layout(sym),
            Self::Ptr(ptr_ty) => ptr_ty.layout(sym),
            Self::Array(array_ty) => array_ty.layout(sym),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum IntTy {
    Normal(NormalIntTy, bool),
    Special(SpecialIntTy, bool),
}
impl IntTy {
    pub const U8: Self = IntTy::Normal(NormalIntTy::Byte, false);
    pub const U16: Self = IntTy::Normal(NormalIntTy::TwoByte, false);
    pub const U32: Self = IntTy::Normal(NormalIntTy::FourByte, false);
    pub const U64: Self = IntTy::Normal(NormalIntTy::EightByte, false);
    pub const I8: Self = IntTy::Normal(NormalIntTy::Byte, true);
    pub const I16: Self = IntTy::Normal(NormalIntTy::TwoByte, true);
    pub const I32: Self = IntTy::Normal(NormalIntTy::FourByte, true);
    pub const I64: Self = IntTy::Normal(NormalIntTy::EightByte, true);

    pub const USIZE: Self = IntTy::Special(SpecialIntTy::Size, false);
    pub const UPTR: Self = IntTy::Special(SpecialIntTy::Ptr, false);
    pub const ISIZE: Self = IntTy::Special(SpecialIntTy::Size, true);
    pub const IPTR: Self = IntTy::Special(SpecialIntTy::Ptr, true);

    pub fn layout(self, sym: &Sym) -> TyLayout {
        assert_eq!(sym.target, Target::LINUX_X64); // Only support 64-bit linux for now, change later for multiple targets

        match self {
            Self::U8 => TyLayout::new(1, 1),
            Self::U16 => TyLayout::new(2, 2),
            Self::U32 => TyLayout::new(4, 4),
            Self::U64 => TyLayout::new(8, 8),
            Self::USIZE => TyLayout::new(8, 8),
            Self::UPTR => TyLayout::new(8, 8),
            Self::I8 => TyLayout::new(1, 1),
            Self::I16 => TyLayout::new(2, 2),
            Self::I32 => TyLayout::new(4, 4),
            Self::I64 => TyLayout::new(8, 8),
            Self::ISIZE => TyLayout::new(8, 8),
            Self::IPTR => TyLayout::new(8, 8),
        }
    }

    pub fn with_signed(self, signed: bool) -> Self {
        match self {
            Self::Normal(ty, _) => Self::Normal(ty, signed),
            Self::Special(ty, _) => Self::Special(ty, signed),
        }
    }

    pub fn is_signed(self) -> bool {
        match self {
            Self::Normal(_, signed) => signed,
            Self::Special(_, signed) => signed,
        }
    }
    pub fn is_normal(self) -> bool {
        matches!(self, Self::Normal(_, _))
    }
    pub fn is_special(self) -> bool {
        matches!(self, Self::Special(_, _))
    }
    pub fn is_byte(self) -> bool {
        matches!(self, Self::Normal(NormalIntTy::Byte, _))
    }
    pub fn is_twobyte(self) -> bool {
        matches!(self, Self::Normal(NormalIntTy::TwoByte, _))
    }
    pub fn is_fourbyte(self) -> bool {
        matches!(self, Self::Normal(NormalIntTy::FourByte, _))
    }
    pub fn is_eightbyte(self) -> bool {
        matches!(self, Self::Normal(NormalIntTy::EightByte, _))
    }
    pub fn is_size(self) -> bool {
        matches!(self, Self::Special(SpecialIntTy::Size, _))
    }
    pub fn is_ptr(self) -> bool {
        matches!(self, Self::Special(SpecialIntTy::Ptr, _))
    }

    pub fn fits(self, value: i128) -> bool {
        let (min, max) = match self {
            Self::U8 => (u8::MIN as i128, u8::MAX as i128),
            Self::U16 => (u16::MIN as i128, u16::MAX as i128),
            Self::U32 => (u32::MIN as i128, u32::MAX as i128),
            Self::U64 => (u64::MIN as i128, u64::MAX as i128),
            Self::USIZE => (u16::MIN as i128, u16::MAX as i128),
            Self::UPTR => (u16::MIN as i128, u16::MAX as i128),

            Self::I8 => (i8::MIN as i128, i8::MAX as i128),
            Self::I16 => (i16::MIN as i128, i16::MAX as i128),
            Self::I32 => (i32::MIN as i128, i32::MAX as i128),
            Self::I64 => (i64::MIN as i128, i64::MAX as i128),
            Self::ISIZE => (i16::MIN as i128, i16::MAX as i128),
            Self::IPTR => (i16::MIN as i128, i16::MAX as i128),
        };

        min <= value && value <= max
    }
    pub fn rank(self) -> u8 {
        match self {
            Self::U8 => 0,
            Self::U16 => 1,
            Self::U32 => 2,
            Self::U64 => 3,
            Self::USIZE => 1,
            Self::UPTR => 1,
            Self::I8 => 0,
            Self::I16 => 1,
            Self::I32 => 2,
            Self::I64 => 3,
            Self::ISIZE => 1,
            Self::IPTR => 1,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum NormalIntTy {
    Byte,
    TwoByte,
    FourByte,
    EightByte,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SpecialIntTy {
    Size,
    Ptr,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunTy {
    pub params: Vec<Ty>,
    pub ret: Ty,
}
impl FunTy {
    pub fn new(params: Vec<Ty>, ret: Ty) -> Self {
        Self { params, ret }
    }

    pub fn layout(&self, sym: &Sym) -> TyLayout {
        assert_eq!(sym.target, Target::LINUX_X64);

        TyLayout::new(8, 8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PtrTy {
    pub pointee: Ty,
    pub mutable: bool,
}
impl PtrTy {
    pub fn new(pointee_ty: Ty, mutable: bool) -> Self {
        Self {
            pointee: pointee_ty,
            mutable,
        }
    }
    pub fn layout(&self, sym: &Sym) -> TyLayout {
        if self.pointee.layout(sym).has_size() {
            TyLayout::new(8, 8)
        }
        else {
            TyLayout::new(16, 8)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArrayTy {
    pub element: Ty,
    pub size: u64,
}
impl ArrayTy {
    pub fn new(element: Ty, size: u64) -> Self {
        Self {
            element,
            size,
        }
    }
    pub fn layout(&self, sym: &Sym) -> TyLayout {
        let (size, align) = self.element.layout(sym).bytes();
        TyLayout::new(size * self.size, align)
    }
}
