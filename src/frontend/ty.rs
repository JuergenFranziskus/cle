use std::{rc::Rc};


#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Error,
    Never,
    Unit,
    Bool,
    Int(IntTy),
    Ptr(Rc<PtrTy>),
    Arr(Rc<ArrTy>),
    Sli(Rc<SliTy>),
    Fun(Rc<FunTy>),
}
impl Ty {
    pub fn ptr(pointee: impl Into<Ty>, mutable: bool) -> Self {
        Self::Ptr(Rc::new(PtrTy { pointee: pointee.into(), mutable }))
    }
    pub fn arr(size: u64, element: impl Into<Ty>) -> Self {
        Self::Arr(Rc::new(ArrTy { element: element.into(), size }))
    }
    pub fn sli(element: impl Into<Ty>) -> Self {
        Self::Sli(Rc::new(SliTy { element: element.into() }))
    }


    pub fn is_sized(&self) -> bool {
        match self {
            Ty::Error => true,
            Ty::Never => true,
            Ty::Unit => true,
            Ty::Bool => true,
            Ty::Int(_int_ty) => true,
            Ty::Ptr(_ptr_ty) => true,
            Ty::Arr(_arr_ty) => true,
            Ty::Sli(_sli_ty) => false,
            Ty::Fun(_fun_ty) => true,
        }
    }

    pub fn is_int(&self) -> bool {
        matches!(self, Self::Int(_))
    }
    pub fn as_int(&self) -> IntTy {
        let Self::Int(ty) = *self else { panic!() };
        ty
    }
    
    pub fn is_never(&self) -> bool {
        matches!(self, Self::Never)
    }
}
impl From<IntTy> for Ty {
    fn from(value: IntTy) -> Self {
        Self::Int(value)
    }
}
impl From<PtrTy> for Ty {
    fn from(value: PtrTy) -> Self {
        Self::Ptr(Rc::new(value))
    }
}
impl From<&PtrTy> for Ty {
    fn from(value: &PtrTy) -> Self {
        Self::Ptr(Rc::new(value.clone()))
    }
}
impl From<Rc<PtrTy>> for Ty {
    fn from(value: Rc<PtrTy>) -> Self {
        Self::Ptr(value)
    }
}
impl From<&Rc<PtrTy>> for Ty {
    fn from(value: &Rc<PtrTy>) -> Self {
        Self::Ptr(Rc::clone(value))
    }
}
impl From<ArrTy> for Ty {
    fn from(value: ArrTy) -> Self {
        Self::Arr(Rc::new(value))
    }
}
impl From<&ArrTy> for Ty {
    fn from(value: &ArrTy) -> Self {
        Self::Arr(Rc::new(value.clone()))
    }
}
impl From<Rc<ArrTy>> for Ty {
    fn from(value: Rc<ArrTy>) -> Self {
        Self::Arr(value)
    }
}
impl From<&Rc<ArrTy>> for Ty {
    fn from(value: &Rc<ArrTy>) -> Self {
        Self::Arr(Rc::clone(value))
    }
}
impl From<SliTy> for Ty {
    fn from(value: SliTy) -> Self {
        Self::Sli(Rc::new(value))
    }
}
impl From<&SliTy> for Ty {
    fn from(value: &SliTy) -> Self {
        Self::Sli(Rc::new(value.clone()))
    }
}
impl From<Rc<SliTy>> for Ty {
    fn from(value: Rc<SliTy>) -> Self {
        Self::Sli(value)
    }
}
impl From<&Rc<SliTy>> for Ty {
    fn from(value: &Rc<SliTy>) -> Self {
        Self::Sli(Rc::clone(value))
    }
}
impl From<FunTy> for Ty {
    fn from(value: FunTy) -> Self {
        Self::Fun(Rc::new(value))
    }
}
impl From<&FunTy> for Ty {
    fn from(value: &FunTy) -> Self {
        Self::Fun(Rc::new(value.clone()))
    }
}
impl From<Rc<FunTy>> for Ty {
    fn from(value: Rc<FunTy>) -> Self {
        Self::Fun(value)
    }
}
impl From<&Rc<FunTy>> for Ty {
    fn from(value: &Rc<FunTy>) -> Self {
        Self::Fun(Rc::clone(value))
    }
}


#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum IntTy {
    Basic(BasicIntTy),
    Special(SpecialIntTy),
}
impl IntTy {
    pub fn signed(self) -> bool {
        match self {
            IntTy::Basic(basic_int_ty) => basic_int_ty.signed,
            IntTy::Special(special_int_ty) => special_int_ty.signed,
        }
    }
    pub fn with_signed(mut self, signed: bool) -> Self {
        match &mut self {
            Self::Basic(ty) => ty.signed = signed,
            Self::Special(ty) => ty.signed = signed,
        }

        self
    }

    pub const U8: Self = Self::Basic(BasicIntTy::U8);
    pub const U16: Self = Self::Basic(BasicIntTy::U16);
    pub const U32: Self = Self::Basic(BasicIntTy::U32);
    pub const U64: Self = Self::Basic(BasicIntTy::U64);
    pub const I8: Self = Self::Basic(BasicIntTy::I8);
    pub const I16: Self = Self::Basic(BasicIntTy::I16);
    pub const I32: Self = Self::Basic(BasicIntTy::I32);
    pub const I64: Self = Self::Basic(BasicIntTy::I64);
    pub const USIZE: Self = Self::Special(SpecialIntTy::USIZE);
    pub const UPTR: Self = Self::Special(SpecialIntTy::UPTR);
    pub const ISIZE: Self = Self::Special(SpecialIntTy::ISIZE);
    pub const IPTR: Self = Self::Special(SpecialIntTy::IPTR);

    pub fn fits(self, value: i128) -> bool {
        let range = match self {
            Self::U8 => u8::MIN as i128..=u8::MAX as i128,
            Self::U16 => u16::MIN as i128..=u16::MAX as i128,
            Self::U32 => u32::MIN as i128..=u32::MAX as i128,
            Self::U64 => u64::MIN as i128..=u64::MAX as i128,
            Self::I8 => i8::MIN as i128..=i8::MAX as i128,
            Self::I16 => i16::MIN as i128..=i16::MAX as i128,
            Self::I32 => i32::MIN as i128..=i32::MAX as i128,
            Self::I64 => i64::MIN as i128..=i64::MAX as i128,
            Self::USIZE => u16::MIN as i128..=u16::MAX as i128,
            Self::UPTR => u16::MIN as i128..=u16::MAX as i128,
            Self::ISIZE => i16::MIN as i128..=i16::MAX as i128,
            Self::IPTR => i16::MIN as i128..=i16::MAX as i128,
        };

        range.contains(&value)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct BasicIntTy {
    pub signed: bool,
    pub kind: BasicIntKind,
}
impl BasicIntTy {
    pub const U8: Self = Self {
        signed: false,
        kind: BasicIntKind::Byte,
    };
    pub const U16: Self = Self {
        signed: false,
        kind: BasicIntKind::TwoByte,
    };
    pub const U32: Self = Self {
        signed: false,
        kind: BasicIntKind::FourByte,
    };
    pub const U64: Self = Self {
        signed: false,
        kind: BasicIntKind::EightByte,
    };
    pub const I8: Self = Self {
        signed: true,
        kind: BasicIntKind::Byte,
    };
    pub const I16: Self = Self {
        signed: true,
        kind: BasicIntKind::TwoByte,
    };
    pub const I32: Self = Self {
        signed: true,
        kind: BasicIntKind::FourByte,
    };
    pub const I64: Self = Self {
        signed: true,
        kind: BasicIntKind::EightByte,
    };
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum BasicIntKind {
    Byte,
    TwoByte,
    FourByte,
    EightByte,
}
impl BasicIntKind {
    pub fn rank(self) -> u8 {
        match self {
            BasicIntKind::Byte => 0,
            BasicIntKind::TwoByte => 1,
            BasicIntKind::FourByte => 2,
            BasicIntKind::EightByte => 3,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpecialIntTy {
    pub signed: bool,
    pub kind: SpecialIntKind,
}
impl SpecialIntTy {
    pub const USIZE: Self = Self {
        signed: false,
        kind: SpecialIntKind::Size,
    };
    pub const UPTR: Self = Self {
        signed: false,
        kind: SpecialIntKind::Ptr,
    };
    pub const ISIZE: Self = Self {
        signed: true,
        kind: SpecialIntKind::Size,
    };
    pub const IPTR: Self = Self {
        signed: true,
        kind: SpecialIntKind::Ptr,
    };
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SpecialIntKind {
    Size,
    Ptr,
}


#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PtrTy {
    pub pointee: Ty,
    pub mutable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArrTy {
    pub element: Ty,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SliTy {
    pub element: Ty,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunTy {
    pub ret: Ty,
    pub params: Vec<Ty>,
}
